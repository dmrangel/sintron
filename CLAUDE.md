# Contexto
Sintron (chamava Spotron até 23/12/2026; config::migrate_from_spotron move os dados antigos).
Player Spotify para Windows: Tauri 2 (UI) + Spotify Web Playback SDK numa janela do Edge `--app`
com perfil próprio + Web API (OAuth PKCE) + CamillaDSP (sidecar, capturando do VB-CABLE).
Plano completo em PLANO.md. Fases 0 a 5 implementadas (23/12/2026).
O SDK NÃO roda no WebView2 do Tauri: o Spotify recusa a licença Widevine dele (HTTP 403).
O Edge do player deve usar o Widevine EMBUTIDO: o baixado pelo component updater (4.10.3112.0) também
leva 403 (faixas pulando). player.rs::pin_bundled_widevine cuida disso; não usar --disable-component-update.
Testes de reprodução devem ser econômicos (poucas faixas, um dispositivo).
Trabalhar uma fase por vez, respeitando os critérios de aceite.

# Regras
- Todo erro encontrado (pelo usuário ou em teste) ganha um teste automático que falharia com ele, no mesmo
  commit da correção: `npm test` (UI, em tests/), `cargo test` (src-tauri) ou, se depende de janela ou
  processo do Windows, spikes/fase0/sdk/player_window_test.py (com o Sintron fechado, também com --troca; --midia toca ~10 s de música).
  Antes de cada commit: `npm test`, `npm run typecheck` e `cargo test`.
  TESTES.md lista cada parte, o que se confere e onde: arquivo ou teste novo entra lá (tests/lista.test.ts cobra). Preset mudou de
  formato: `SINTRON_ATUALIZA=1 cargo test preset_igual` refaz tests/preset.json. Mexeu na Web API: `npm run test:externos`.
- Nunca implementar download, cache offline ou gravação de faixas. A captura do VB-CABLE é só
  para o DSP; nada de áudio vai para disco.
- Visualizador (vis.rs, visualizer.ts, light.ts em WebGL2): pedido do usuário em 23/12/2026, que antes não queria. A política do Spotify (III.6 e
  III.13) provavelmente o proíbe: manter opcional, só em memória, e nunca animar, borrar ou cobrir a capa. Tirar cores dela pode.
- O librespot foi descartado (o Spotify recusa a chave de áudio desta conta, librespot#1649).
  Não reintroduzir sem evidência nova. Registro em spikes/arquivo/librespot/.
- Antes de usar qualquer endpoint da Web API, recurso do SDK ou config do CamillaDSP, conferir a
  documentação atual: o Spotify restringiu o modo de desenvolvimento em 2024 e 2026
  (hoje nível "Personal"). Limites conferidos em 23/12/2026 no topo de src-tauri/src/library.rs.
  Versão fixada: CamillaDSP 4.1.3 (não usar 5.0-beta).
- Cota da Web API: vale para a conta de desenvolvedor inteira e busca de vários itens conta um por item. Não ler listas inteiras
  ao abrir o app; depois de um 429, spotify.rs não chama o endpoint até o Retry-After acabar.
- OAuth: Authorization Code com PKCE. Redirect em http://127.0.0.1:<porta>/callback
  (o Spotify não aceita `localhost`).
- Áudio: o msedge.exe do player toca no "CABLE Input (VB-Audio Virtual Cable)" (preferência por
  executável, que vale para todo o Edge: route.rs põe ao abrir e tem de devolver ao fechar); o CamillaDSP captura "CABLE Output" via WASAPI shared com
  enable_rate_adjust + AsyncSinc. Ele só resolve a saída ao abrir (`device: null` não acompanha fone que sai e
  volta): dsp/output.rs vigia as saídas e manda o nome e a taxa da certa. Valores validados: chunksize 1024, target_level 1024 (spikes/fase0/vbcable.yml).
  WASAPI shared exige samplerate igual ao formato padrão de cada dispositivo (cabo 48000 Hz; o da saída é lido na hora).
- Toolchain Rust: MSVC. Shell para pipes binários: cmd ou PowerShell 7+, nunca PowerShell 5.
- Efeitos que o CamillaDSP não faz (saturação, ambiência, tom, auto-gain…) ficam em src-tauri/src/dsp/fx/: o Sintron captura o
  cabo, processa e escreve na entrada padrão do CamillaDSP. Só entra no caminho quando algum é ligado. Mesma lista de efeitos do
  Vértice (github.com/skoolag3/VerticePlayerPC): o autor autorizou usar tudo (dito pelo usuário em 27/12/2026).
- Valor que um efeito guarda de uma amostra para a outra passa por `settle` (fx/blocks.rs): sem isso, em silêncio ele gasta um núcleo inteiro.
- Tudo que pode passar de 0 dBFS (reforço, pré-amplificação, qualquer filtro) tem de contar em Job::active e no Meter (fx/limit.rs):
  o Limiter do CamillaDSP corta a onda. fx/tests.rs mede cada curva e efeito com música alta.
- Modo sem Premium (appmode.rs): o aplicativo oficial do Spotify toca e o Sintron só equaliza e controla pelo Windows.
  Os anúncios passam como vêm: nunca silenciar, pular ou detectar.
  route.rs manda o som dele para o cabo sozinho e devolve ao sair do modo ou fechar o app.
- Tela do equalizador: uma seção por vez, pelo menu do topo, sem rolar em 1280×720. Efeito novo entra numa seção existente.
- Presets de DSP ficam em JSON próprio (formato em PLANO.md), nunca YAML do CamillaDSP direto.
- Registro de problemas em logbook.rs (`sintron.log`): nunca escrever nele nomes de músicas, tokens ou Client ID. Nada grande (capa, listas) vai
  por `emit`: a tela não devolve a memória; mandar um número e deixar a tela pedir por `invoke`.
- Medir a RAM ao fim de cada fase e registrar em PLANO.md.
- Frontend: Vue 3 + Tailwind. Componentes usam só tokens --app-* (tokens.css), nunca cores fixas.
- Valores de tema vêm de packages/assets/styles/variables.css do repositório modrinth/code.
  Copiar valores, não inventar. Ler o LICENSE do pacote antes de copiar arquivos inteiros.
  Nunca usar logo, nome ou ícones da marca Modrinth.
- Nunca commitar Client ID secreto, tokens ou refresh tokens (o fluxo PKCE não usa client secret).

# Ambiente
- O app do Claude é empacotado (MSIX): o que um processo aberto por ele grava em %APPDATA% e %LOCALAPPDATA%
  vai para `Packages\Claude_*\LocalCache`, invisível para o Sintron aberto pelo usuário. Abrir o app pelo
  terminal do usuário (painel Terminal), não por Bash/PowerShell da sessão, para usar os dados reais.
- Sessões na nuvem (Linux) não têm áudio, Windows, Widevine nem VB-CABLE: lá só se escreve e
  compila código. Os testes de áudio rodam na máquina Windows do usuário.
- Na máquina do usuário: Rust 1.100 MSVC, Build Tools 2022, Python 3.14 (pip global quebrado ao
  gerar launchers: usar o .venv em spikes/fase0/).
