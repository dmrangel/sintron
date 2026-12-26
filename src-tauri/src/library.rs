//! Navegação (Fase 3): busca, biblioteca, playlists, álbuns, artistas, fila e curtidas pela Web API.
//! As respostas viram um formato único e pequeno (`Item`/`Page`) para a UI.
//!
//! Endpoints conferidos na documentação em 23/12/2026 (nível Personal):
//! - busca: `limit` máx. 10; álbuns de artista: máx. 10; bibliotecas: máx. 50; playlist: máx. 100
//! - faixas de playlist: `/playlists/{id}/items`, chave `item` (`track` está obsoleta)
//! - total de faixas da playlist: `items.total` (`tracks.total` está obsoleto)
//! - salvar/remover/consultar curtidas: `/me/library` e `/me/library/contains` com `uris` (máx. 40)
//! - vários álbuns (`/albums?ids=`): de volta ao nível Personal em dez/2026, já com as 50 primeiras faixas
//! Não existem para apps pessoais: principais músicas do artista (saiu em fev/2026), recomendações, artistas relacionados e playlists editoriais (404).

use crate::AppState;
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Ref {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Item {
    pub kind: String,
    pub id: String,
    pub uri: String,
    pub name: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub duration_ms: Option<u64>,
    pub artists: Vec<Ref>,
    pub album: Option<Ref>,
    /// Dono da playlist: a UI não oferece "remover" nas do próprio usuário (seria apagar).
    pub owner: Option<String>,
    pub playable: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
    pub total: u64,
    /// Offset da próxima página, ou None se acabou.
    pub next: Option<u64>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

/// Cards e cabeçalhos: 300 px. Linhas de faixa (40 px na tela): 64 px. Cada capa de 300 px ocupa
/// ~350 KB decodificada; com centenas de linhas isso pesava dezenas de MB na interface.
const COVER: u64 = 200;
const THUMB: u64 = 60;

/// Menor imagem com pelo menos `min` px de largura.
fn image(v: &Value, min: u64) -> Option<String> {
    let imgs = v.as_array()?;
    imgs.iter()
        .filter(|i| i["width"].as_u64().is_some_and(|w| w >= min))
        .min_by_key(|i| i["width"].as_u64())
        .or_else(|| imgs.first())
        .and_then(|i| i["url"].as_str())
        .map(str::to_owned)
}

fn refs(v: &Value) -> Vec<Ref> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| Some(Ref { id: x["id"].as_str()?.into(), name: text(&x["name"]) })).collect())
        .unwrap_or_default()
}

/// Converte qualquer objeto do Spotify. None para nulos (faixa removida, resultado vazio da busca).
pub fn item(v: &Value) -> Option<Item> {
    let kind = v["type"].as_str()?;
    let uri = v["uri"].as_str()?;
    let artists = refs(&v["artists"]);
    let names = artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    let (subtitle, img, album) = match kind {
        "track" => {
            let al = &v["album"];
            (names, image(&al["images"], THUMB), al["id"].as_str().map(|id| Ref { id: id.into(), name: text(&al["name"]) }))
        }
        "episode" => (text(&v["show"]["name"]), image(&v["images"], THUMB).or_else(|| image(&v["show"]["images"], THUMB)), None),
        "album" => {
            let year = v["release_date"].as_str().and_then(|d| d.get(..4)).unwrap_or("");
            let sub = if year.is_empty() { names } else { format!("{names} · {year}") };
            (sub, image(&v["images"], COVER), None)
        }
        "playlist" => {
            let total = v["items"]["total"].as_u64().or_else(|| v["tracks"]["total"].as_u64());
            let owner = text(&v["owner"]["display_name"]);
            (total.map_or(owner.clone(), |t| format!("{owner} · {t} faixas")), image(&v["images"], COVER), None)
        }
        "artist" => ("Artista".into(), image(&v["images"], COVER), None),
        _ => (String::new(), image(&v["images"], COVER), None),
    };
    Some(Item {
        kind: kind.into(),
        id: text(&v["id"]),
        uri: uri.into(),
        name: text(&v["name"]),
        subtitle,
        image: img,
        duration_ms: v["duration_ms"].as_u64(),
        artists,
        album,
        owner: v["owner"]["id"].as_str().map(str::to_owned),
        // Arquivos locais não tocam pelo SDK.
        playable: v["is_playable"].as_bool().unwrap_or(true) && !v["is_local"].as_bool().unwrap_or(false),
    })
}

/// Página com offset. `unwrap` diz em que chave o objeto vem embrulhado ("track", "album", "item").
pub fn page(v: &Value, unwrap: Option<&str>) -> Page {
    let raw = v["items"].as_array().map(Vec::as_slice).unwrap_or_default();
    let items = raw.iter().filter_map(|x| item(unwrap.map_or(x, |k| &x[k]))).collect();
    let next = v["next"].as_str().map(|_| v["offset"].as_u64().unwrap_or(0) + raw.len() as u64);
    // Página vazia com "next" não pode virar laço infinito na UI.
    Page { items, total: v["total"].as_u64().unwrap_or(0), next: next.filter(|_| !raw.is_empty()) }
}

fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some(()).ok_or_else(|| "ID do Spotify inválido".into())
}

async fn call(app: AppHandle, method: Method, path: String, query: Vec<(&'static str, String)>, body: Option<Value>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let cid = state.client_id().ok_or("sem Client ID")?;
        let (status, v) = state.spotify.api(&cid, method, &path, &query, body)?;
        match status {
            200..=299 => Ok(v),
            403 => Err("o Spotify negou o acesso; entre na conta de novo para renovar as permissões".into()),
            404 if path.starts_with("/me/player") => Err(crate::player::GONE.into()),
            404 => Err("não encontrado (playlists criadas pelo Spotify não abrem em apps pessoais)".into()),
            _ => Err(format!("Spotify respondeu HTTP {status} {}", v["error"]["message"].as_str().unwrap_or(""))),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn get(app: AppHandle, path: impl Into<String>, query: Vec<(&'static str, String)>) -> Result<Value, String> {
    call(app, Method::GET, path.into(), query, None).await
}

fn paging(limit: u32, offset: u64) -> Vec<(&'static str, String)> {
    vec![("limit", limit.to_string()), ("offset", offset.to_string())]
}

#[derive(Serialize)]
pub struct Profile {
    id: String,
    name: String,
    image: Option<String>,
}

fn profile(v: &Value) -> Profile {
    let id = text(&v["id"]);
    // O nome de exibição pode vir nulo.
    let name = v["display_name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&id).to_owned();
    Profile { image: image(&v["images"], THUMB), id, name }
}

#[tauri::command]
pub async fn lib_profile(app: AppHandle) -> Result<Profile, String> {
    Ok(profile(&get(app, "/me", vec![]).await?))
}

#[derive(Default, Serialize)]
pub struct SearchResult {
    tracks: Page,
    artists: Page,
    albums: Page,
    playlists: Page,
}

/// `kinds`: "track,artist,album,playlist" (primeira busca) ou um só tipo ("carregar mais").
#[tauri::command]
pub async fn lib_search(app: AppHandle, q: String, kinds: String, offset: u64) -> Result<SearchResult, String> {
    if q.trim().is_empty() {
        return Ok(SearchResult::default());
    }
    let mut query = paging(10, offset);
    query.push(("q", q.trim().to_owned()));
    query.push(("type", kinds));
    let v = get(app, "/search", query).await?;
    Ok(SearchResult {
        tracks: page(&v["tracks"], None),
        artists: page(&v["artists"], None),
        albums: page(&v["albums"], None),
        playlists: page(&v["playlists"], None),
    })
}

#[tauri::command]
pub async fn lib_playlists(app: AppHandle, offset: u64) -> Result<Page, String> {
    Ok(page(&get(app, "/me/playlists", paging(50, offset)).await?, None))
}

#[tauri::command]
pub async fn lib_liked(app: AppHandle, offset: u64) -> Result<Page, String> {
    Ok(page(&get(app, "/me/tracks", paging(50, offset)).await?, Some("track")))
}

#[tauri::command]
pub async fn lib_albums(app: AppHandle, offset: u64) -> Result<Page, String> {
    Ok(page(&get(app, "/me/albums", paging(50, offset)).await?, Some("album")))
}

#[tauri::command]
pub async fn lib_playlist_items(app: AppHandle, id: String, offset: u64) -> Result<Page, String> {
    check_id(&id)?;
    Ok(page(&get(app, format!("/playlists/{id}/items"), paging(100, offset)).await?, Some("item")))
}

#[derive(Serialize)]
pub struct Detail {
    info: Item,
    page: Page,
}

#[tauri::command]
pub async fn lib_album(app: AppHandle, id: String, offset: u64) -> Result<Detail, String> {
    check_id(&id)?;
    let v = get(app.clone(), format!("/albums/{id}"), vec![]).await?;
    let info = item(&v).ok_or("álbum vazio")?;
    let mut p = if offset == 0 {
        page(&v["tracks"], None)
    } else {
        page(&get(app, format!("/albums/{id}/tracks"), paging(50, offset)).await?, None)
    };
    in_album(&mut p.items, &v);
    Ok(Detail { info, page: p })
}

/// Faixas de álbum vêm sem capa nem álbum: completa com os do próprio álbum.
fn in_album(tracks: &mut [Item], album: &Value) {
    let thumb = image(&album["images"], THUMB);
    for t in tracks {
        t.image = thumb.clone();
        t.album = Some(Ref { id: text(&album["id"]), name: text(&album["name"]) });
    }
}

#[tauri::command]
pub async fn lib_artist(app: AppHandle, id: String) -> Result<Item, String> {
    check_id(&id)?;
    item(&get(app, format!("/artists/{id}"), vec![]).await?).ok_or_else(|| "artista vazio".into())
}

#[tauri::command]
pub async fn lib_artist_albums(app: AppHandle, id: String, offset: u64) -> Result<Page, String> {
    check_id(&id)?;
    let mut q = paging(10, offset);
    q.push(("include_groups", "album,single".into()));
    Ok(page(&get(app, format!("/artists/{id}/albums"), q).await?, None))
}

/// Faixas do álbum em que o artista canta (coletâneas e participações trazem as de outros).
fn songs_by(artist: &str, album: &Value, tracks: &Value) -> Vec<Item> {
    let mut items = page(tracks, None).items;
    items.retain(|t| t.artists.iter().any(|a| a.id == artist));
    in_album(&mut items, album);
    items
}

/// Todas as músicas do artista, 10 lançamentos por vez (2 pedidos). `total` e `next` contam lançamentos.
#[tauri::command]
pub async fn lib_artist_songs(app: AppHandle, id: String, offset: u64) -> Result<Page, String> {
    check_id(&id)?;
    let mut q = paging(10, offset);
    q.push(("include_groups", "album,single,compilation,appears_on".into()));
    let albums = page(&get(app.clone(), format!("/artists/{id}/albums"), q).await?, None);
    let mut out = Page { items: vec![], total: albums.total, next: albums.next };
    if albums.items.is_empty() {
        return Ok(out);
    }
    let ids = albums.items.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(",");
    let v = get(app.clone(), "/albums", vec![("ids", ids)]).await?;
    for album in v["albums"].as_array().into_iter().flatten().filter(|a| a.is_object()) {
        out.items.extend(songs_by(&id, album, &album["tracks"]));
        let mut next = page(&album["tracks"], None).next;
        while let Some(o) = next {
            let more = get(app.clone(), format!("/albums/{}/tracks", text(&album["id"])), paging(50, o)).await?;
            out.items.extend(songs_by(&id, album, &more));
            next = page(&more, None).next;
        }
    }
    Ok(out)
}

/// Tocadas recentemente, sem repetir faixa (paginação por cursor: só a primeira página).
#[tauri::command]
pub async fn lib_recent(app: AppHandle) -> Result<Page, String> {
    let mut p = page(&get(app, "/me/player/recently-played", vec![("limit", "50".into())]).await?, Some("track"));
    let mut seen = std::collections::HashSet::new();
    p.items.retain(|i| seen.insert(i.uri.clone()));
    p.next = None;
    Ok(p)
}

#[tauri::command]
pub async fn lib_top(app: AppHandle, kind: String) -> Result<Page, String> {
    if kind != "tracks" && kind != "artists" {
        return Err("tipo inválido".into());
    }
    Ok(page(&get(app, format!("/me/top/{kind}"), vec![("limit", "20".into()), ("time_range", "short_term".into())]).await?, None))
}

#[derive(Serialize)]
pub struct Queue {
    current: Option<Item>,
    next: Vec<Item>,
}

#[tauri::command]
pub async fn lib_queue(app: AppHandle) -> Result<Queue, String> {
    let v = get(app, "/me/player/queue", vec![]).await?;
    let next = v["queue"].as_array().map(|a| a.iter().filter_map(item).collect()).unwrap_or_default();
    Ok(Queue { current: item(&v["currently_playing"]), next })
}

#[tauri::command]
pub async fn lib_are_liked(app: AppHandle, uris: Vec<String>) -> Result<Vec<bool>, String> {
    if uris.is_empty() || uris.len() > 40 {
        return Err("consulte de 1 a 40 faixas por vez".into());
    }
    let v = get(app, "/me/library/contains", vec![("uris", uris.join(","))]).await?;
    let liked: Vec<bool> = v.as_array().map(|a| a.iter().filter_map(Value::as_bool).collect()).unwrap_or_default();
    // Resposta incompleta trocaria o coração de uma faixa pelo de outra.
    (liked.len() == uris.len()).then_some(liked).ok_or_else(|| "resposta inesperada do Spotify".into())
}

#[tauri::command]
pub async fn lib_set_liked(app: AppHandle, uris: Vec<String>, liked: bool) -> Result<(), String> {
    if uris.is_empty() || uris.len() > 40 {
        return Err("altere de 1 a 40 faixas por vez".into());
    }
    let method = if liked { Method::PUT } else { Method::DELETE };
    call(app, method, "/me/library".into(), vec![("uris", uris.join(","))], None).await.map(|_| ())
}

fn device(app: &AppHandle) -> Result<String, String> {
    let id = app.state::<AppState>().device_id.lock().unwrap().clone();
    id.ok_or_else(|| "o player ainda está conectando; tente em alguns segundos".into())
}

/// Toca um contexto (álbum/playlist/artista), opcionalmente a partir de uma faixa.
#[tauri::command]
pub async fn play_context(app: AppHandle, context: String, start: Option<String>, position_ms: Option<u64>) -> Result<(), String> {
    let dev = device(&app)?;
    let mut body = json!({ "context_uri": context });
    if let Some(uri) = start {
        body["offset"] = json!({ "uri": uri });
        body["position_ms"] = json!(position_ms.unwrap_or(0));
    }
    call(app, Method::PUT, "/me/player/play".into(), vec![("device_id", dev)], Some(body)).await.map(|_| ())
}

/// Toca uma lista de faixas na ordem (curtidas, busca, recentes: não têm contexto próprio).
#[tauri::command]
pub async fn play_tracks(app: AppHandle, uris: Vec<String>, position_ms: Option<u64>) -> Result<(), String> {
    let dev = device(&app)?;
    let uris: Vec<_> = uris.into_iter().take(100).collect();
    call(app, Method::PUT, "/me/player/play".into(), vec![("device_id", dev)], Some(json!({ "uris": uris, "position_ms": position_ms.unwrap_or(0) }))).await.map(|_| ())
}

#[tauri::command]
pub async fn queue_add(app: AppHandle, uri: String) -> Result<(), String> {
    let dev = device(&app)?;
    call(app, Method::POST, "/me/player/queue".into(), vec![("uri", uri), ("device_id", dev)], None).await.map(|_| ())
}

#[tauri::command]
pub async fn set_shuffle(app: AppHandle, on: bool) -> Result<(), String> {
    let dev = device(&app)?;
    call(app, Method::PUT, "/me/player/shuffle".into(), vec![("state", on.to_string()), ("device_id", dev)], None).await.map(|_| ())
}

/// `mode`: "off", "context" ou "track".
#[tauri::command]
pub async fn set_repeat(app: AppHandle, mode: String) -> Result<(), String> {
    let dev = device(&app)?;
    call(app, Method::PUT, "/me/player/repeat".into(), vec![("state", mode), ("device_id", dev)], None).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Value {
        json!({ "type": "track", "id": id, "uri": format!("spotify:track:{id}"), "name": "Quadros", "duration_ms": 1000,
            "artists": [{ "id": "a1", "name": "BK" }, { "id": "a2", "name": "JXNV$" }],
            "album": { "id": "al", "name": "Disco", "images": [{ "url": "g", "width": 640 }, { "url": "m", "width": 300 }, { "url": "p", "width": 64 }] } })
    }

    #[test]
    fn faixa() {
        let i = item(&track("t1")).unwrap();
        assert_eq!(i.subtitle, "BK, JXNV$");
        assert_eq!(i.image.as_deref(), Some("p"), "linha de faixa usa a miniatura");
        let album = json!({ "type": "album", "id": "al", "uri": "spotify:album:al", "name": "Disco", "images": track("t")["album"]["images"] });
        assert_eq!(item(&album).unwrap().image.as_deref(), Some("m"), "card usa a de 300 px");
        assert_eq!(i.album.unwrap().id, "al");
        assert!(item(&Value::Null).is_none());
    }

    #[test]
    fn musicas_do_artista_em_coletanea() {
        let mut other = track("t2");
        other["artists"] = json!([{ "id": "zz", "name": "Outro" }]);
        let album = json!({ "id": "col", "name": "Coletânea", "images": [{ "url": "c", "width": 64 }] });
        let r = songs_by("a2", &album, &json!({ "items": [track("t1"), other], "next": null }));
        assert_eq!(r.len(), 1, "a faixa de outro artista fica de fora");
        assert_eq!((r[0].id.as_str(), r[0].image.as_deref(), r[0].album.as_ref().unwrap().id.as_str()), ("t1", Some("c"), "col"));
    }

    #[test]
    fn paginas() {
        // Item removido da playlist vem nulo: some da lista, mas conta no offset.
        let v = json!({ "items": [{ "item": track("t1") }, { "item": null }], "offset": 100, "total": 150, "next": "url" });
        let p = page(&v, Some("item"));
        assert_eq!((p.items.len(), p.total, p.next), (1, 150, Some(102)));
        let end = json!({ "items": [{ "item": track("t1") }], "offset": 0, "total": 1, "next": null });
        assert_eq!(page(&end, Some("item")).next, None);
        let empty = json!({ "items": [], "offset": 50, "total": 90, "next": "url" });
        assert_eq!(page(&empty, None).next, None, "página vazia não pode virar laço");
    }

    #[test]
    fn playlist_usa_items_total() {
        let v = json!({ "type": "playlist", "id": "p", "uri": "spotify:playlist:p", "name": "X", "images": null,
            "owner": { "display_name": "davi" }, "items": { "total": 22 }, "tracks": { "total": 1 } });
        assert_eq!(item(&v).unwrap().subtitle, "davi · 22 faixas");
    }

    #[test]
    fn perfil_e_dono_da_playlist() {
        let p = profile(&json!({ "id": "u1", "display_name": null, "images": [] }));
        assert_eq!((p.name.as_str(), p.image), ("u1", None));
        let p = profile(&json!({ "id": "u1", "display_name": "Ana", "images": [{ "url": "f", "width": null }] }));
        assert_eq!((p.name.as_str(), p.image.as_deref()), ("Ana", Some("f")));
        let v = json!({ "type": "playlist", "id": "p", "uri": "spotify:playlist:p", "name": "X", "owner": { "id": "u1" } });
        assert_eq!(item(&v).unwrap().owner.as_deref(), Some("u1"));
    }

    #[test]
    fn ids() {
        assert!(check_id("37i9dQZF1DXcBWIGoYBM5M").is_ok());
        assert!(check_id("../me").is_err());
        assert!(check_id("").is_err());
    }
}
