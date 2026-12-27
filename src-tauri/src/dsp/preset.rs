//! Formato próprio de preset (JSON, portátil para o futuro app Android) e conversão para a config
//! do CamillaDSP 4.1.3. Nomes de filtros conferidos em src/config/mod.rs da tag v4.1.3:
//! Biquad Peaking/Lowshelf/Highshelf {freq, gain, q}; Lowpass/Highpass/Notch/Bandpass/Allpass {freq, q};
//! Gain {gain, scale}; Limiter {clip_limit, soft_clip}.
//! A config é gerada como JSON (YAML aceita JSON) e enviada com o comando WebSocket SetConfigJson.

use serde::{Deserialize, Serialize};
use super::extras::{self, Channels, Loudness, Protection};
use super::fx::Effects;
use super::spatial::{self, Ambiophonics, Crossfeed};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterType {
    Peaking,
    Lowshelf,
    Highshelf,
    Lowpass,
    Highpass,
    Notch,
    Bandpass,
    Allpass,
}

impl FilterType {
    pub fn has_gain(self) -> bool {
        matches!(self, FilterType::Peaking | FilterType::Lowshelf | FilterType::Highshelf)
    }
    fn camilla(self) -> &'static str {
        match self {
            FilterType::Peaking => "Peaking",
            FilterType::Lowshelf => "Lowshelf",
            FilterType::Highshelf => "Highshelf",
            FilterType::Lowpass => "Lowpass",
            FilterType::Highpass => "Highpass",
            FilterType::Notch => "Notch",
            FilterType::Bandpass => "Bandpass",
            FilterType::Allpass => "Allpass",
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Band {
    #[serde(rename = "type")]
    pub kind: FilterType,
    pub freq: f64,
    #[serde(default)]
    pub gain_db: f64,
    pub q: f64,
    #[serde(default = "yes")]
    pub enabled: bool,
}

/// Correção de resposta (AutoEQ): fica separada do EQ do usuário e as duas valem ao mesmo tempo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Correction {
    pub name: String,
    pub preamp_db: f64,
    pub filters: Vec<Band>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limiter {
    #[serde(default = "yes")]
    pub enabled: bool,
    pub clip_limit_db: f64,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { enabled: true, clip_limit_db: -0.1 }
    }
}

/// Onde o equalizador atua: nos dois canais, só no centro (voz, baixo) ou só nas laterais (ambiente).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EqTarget {
    #[default]
    Stereo,
    Mid,
    Side,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub preamp_db: f64,
    #[serde(default)]
    pub filters: Vec<Band>,
    #[serde(default)]
    pub eq_target: EqTarget,
    #[serde(default)]
    pub correction: Option<Correction>,
    #[serde(default)]
    pub limiter: Limiter,
    /// Fones. Exclui o R.A.C.E. (se os dois vierem ligados, vale o R.A.C.E.).
    #[serde(default)]
    pub crossfeed: Crossfeed,
    /// Caixas (Ambiophonic R.A.C.E.).
    #[serde(default)]
    pub ambiophonics: Ambiophonics,
    /// Mono, troca L/R, fase, balanço e atraso por canal.
    #[serde(default)]
    pub channels: Channels,
    /// Corte subsônico/ultrassônico.
    #[serde(default)]
    pub protection: Protection,
    /// Loudness adaptativo (acompanha o volume do app).
    #[serde(default)]
    pub loudness: Loudness,
    /// Efeitos que rodam antes do CamillaDSP (fx).
    #[serde(default)]
    pub effects: Effects,
    /// Efeitos ainda não implementados ficam guardados sem uso.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            name: "Plano".into(),
            preamp_db: 0.0,
            filters: vec![],
            eq_target: EqTarget::Stereo,
            correction: None,
            limiter: Limiter::default(),
            crossfeed: Crossfeed::default(),
            ambiophonics: Ambiophonics::default(),
            channels: Channels::default(),
            protection: Protection::default(),
            loudness: Loudness::default(),
            effects: Effects::default(),
            extra: Map::new(),
        }
    }
}

/// Parâmetros de dispositivo (validados no Spike B).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Devices {
    /// Taxa de processamento: a do formato padrão da saída (ver Dsp::devices).
    pub samplerate: u32,
    /// Taxa do cabo.
    #[serde(default = "cable_rate")]
    pub capture_samplerate: u32,
    pub chunksize: u32,
    pub target_level: u32,
    pub capture_device: String,
    /// O som vem dos efeitos (fx::stage) pela entrada padrão, e não direto do cabo.
    #[serde(skip)]
    pub piped: bool,
    /// Saída escolhida pelo usuário; None = a padrão do Windows (ver output::pick).
    pub playback_device: Option<String>,
}

fn cable_rate() -> u32 {
    48000
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            samplerate: 48000,
            capture_samplerate: cable_rate(),
            chunksize: 1024,
            target_level: 1024,
            capture_device: "CABLE Output (VB-Audio Virtual Cable)".into(),
            piped: false,
            playback_device: None,
        }
    }
}

fn biquad(b: &Band) -> Value {
    let mut p = json!({ "type": b.kind.camilla(), "freq": b.freq, "q": b.q });
    if b.kind.has_gain() {
        p["gain"] = json!(b.gain_db);
    }
    json!({ "type": "Biquad", "parameters": p })
}

/// O CamillaDSP recusa a config inteira por um filtro fora do que a taxa da saída alcança (fone em modo de chamada: 16000 Hz)
/// ou com Q zero. Esses não teriam efeito audível: ficam de fora, e o preset salvo não muda.
fn playable(p: &Preset, rate: f64) -> Preset {
    let mut p = p.clone();
    let bad = |b: &Band| !(b.freq >= 1.0 && b.freq < 0.49 * rate && b.q > 0.0 && b.gain_db.is_finite());
    p.filters.iter_mut().filter(|b| bad(b)).for_each(|b| b.enabled = false);
    if let Some(c) = &mut p.correction {
        c.filters.iter_mut().filter(|b| bad(b)).for_each(|b| b.enabled = false);
    }
    for hz in [&mut p.protection.subsonic_hz, &mut p.protection.ultrasonic_hz] {
        if *hz >= 0.49 * rate || *hz < 0.0 {
            *hz = 0.0;
        }
    }
    p
}

/// Gera a config completa do CamillaDSP. `enabled == false` = bypass (só o limiter fica, se ligado).
/// Pipeline: mono/troca → [preamp, correção, EQ] → efeito espacial → fase/balanço/atraso por canal
/// → proteção + loudness → limiter. O volume principal do CamillaDSP vem depois de tudo.
pub fn to_camilla(preset: &Preset, devices: &Devices, enabled: bool) -> Value {
    let preset = &playable(preset, devices.samplerate as f64);
    let mut filters = Map::new();
    let mut mixers = Map::new();
    let mut pipeline: Vec<Value> = vec![];
    let mut names: Vec<String> = vec![];

    if enabled {
        if let Some(m) = extras::channel_mixer(&preset.channels) {
            mixers.insert("ch_mix".into(), m);
            pipeline.push(json!({ "type": "Mixer", "name": "ch_mix" }));
        }
        let corr = preset.correction.as_ref().filter(|c| c.enabled);
        let preamp = preset.preamp_db + corr.map_or(0.0, |c| c.preamp_db);
        if preamp != 0.0 {
            filters.insert("preamp".into(), json!({ "type": "Gain", "parameters": { "gain": preamp, "scale": "dB" } }));
            names.push("preamp".into());
        }
        if let Some(c) = corr {
            for (i, b) in c.filters.iter().enumerate().filter(|(_, b)| b.enabled) {
                let n = format!("corr_{i}");
                filters.insert(n.clone(), biquad(b));
                names.push(n);
            }
        }
        let ms = preset.eq_target != EqTarget::Stereo && preset.filters.iter().any(|b| b.enabled);
        if ms {
            // A correção do fone vale para os dois canais; só o EQ do usuário vai para o centro ou as laterais.
            if !names.is_empty() {
                pipeline.push(json!({ "type": "Filter", "channels": [0, 1], "names": std::mem::take(&mut names) }));
            }
            // L/R → centro/laterais (metade da soma, metade da diferença) e de volta.
            for (name, g) in [("ms_in", 0.5), ("ms_out", 1.0)] {
                let row = |dest: usize, right: f64| json!({ "dest": dest, "sources": [
                    { "channel": 0, "gain": g, "scale": "linear" }, { "channel": 1, "gain": right, "scale": "linear" }] });
                mixers.insert(name.into(), json!({ "channels": { "in": 2, "out": 2 }, "mapping": [row(0, g), row(1, -g)] }));
            }
            pipeline.push(json!({ "type": "Mixer", "name": "ms_in" }));
        }
        for (i, b) in preset.filters.iter().enumerate().filter(|(_, b)| b.enabled) {
            let n = format!("eq_{i}");
            filters.insert(n.clone(), biquad(b));
            names.push(n);
        }
        if !names.is_empty() {
            let channels = match preset.eq_target {
                EqTarget::Mid if ms => json!([0]),
                EqTarget::Side if ms => json!([1]),
                _ => json!([0, 1]),
            };
            pipeline.push(json!({ "type": "Filter", "description": "EQ", "channels": channels, "names": names }));
        }
        if ms {
            pipeline.push(json!({ "type": "Mixer", "name": "ms_out" }));
        }
        // O R.A.C.E. roda antes (fx).
        let space = (preset.crossfeed.enabled && !preset.ambiophonics.enabled).then(|| spatial::crossfeed(&preset.crossfeed));
        if let Some(sp) = space {
            filters.extend(sp.filters);
            mixers.extend(sp.mixers);
            pipeline.extend(sp.steps);
        }
        let (left, right) = extras::per_channel(&preset.channels, &mut filters);
        for (ch, names) in [(0, left), (1, right)] {
            if !names.is_empty() {
                pipeline.push(json!({ "type": "Filter", "channels": [ch], "names": names }));
            }
        }
        let post = extras::protection_and_loudness(&preset.protection, &preset.loudness, &mut filters);
        if !post.is_empty() {
            pipeline.push(json!({ "type": "Filter", "channels": [0, 1], "names": post }));
        }
    }
    let tail = if preset.limiter.enabled {
        filters.insert(
            "limiter".into(),
            json!({ "type": "Limiter", "parameters": { "clip_limit": preset.limiter.clip_limit_db, "soft_clip": false } }),
        );
        Some("limiter")
    } else if pipeline.is_empty() {
        // Pipeline precisa de pelo menos um passo: ganho de 0 dB é transparente.
        filters.insert("passthrough".into(), json!({ "type": "Gain", "parameters": { "gain": 0.0, "scale": "dB" } }));
        Some("passthrough")
    } else {
        None
    };
    if let Some(t) = tail {
        pipeline.push(json!({ "type": "Filter", "channels": [0, 1], "names": [t] }));
    }

    let capture = if devices.piped {
        json!({ "type": "Stdin", "channels": 2, "format": "F32_LE" })
    } else {
        json!({ "type": "Wasapi", "channels": 2, "device": devices.capture_device, "format": "F32", "exclusive": false, "loopback": false })
    };
    let mut cfg = json!({
        "title": format!("Sintron - {}", preset.name),
        "devices": {
            "samplerate": devices.samplerate,
            "capture_samplerate": devices.capture_samplerate,
            "chunksize": devices.chunksize,
            "queuelimit": 4,
            "enable_rate_adjust": true,
            "target_level": devices.target_level,
            "adjust_period": 10,
            "resampler": { "type": "AsyncSinc", "profile": "Balanced" },
            "silence_threshold": -100,
            "silence_timeout": 3.0,
            "capture": capture,
            "playback": { "type": "Wasapi", "channels": 2, "device": devices.playback_device, "format": "F32", "exclusive": false },
        },
        "filters": filters,
        "pipeline": pipeline,
    });
    if !mixers.is_empty() {
        cfg["mixers"] = Value::Object(mixers);
    }
    cfg
}

/// Importa o formato paramétrico do AutoEQ ("ParametricEQ.txt"):
///   Preamp: -6.2 dB
///   Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.71
///   Filter 2: ON PK Fc 2000 Hz Gain -3.1 dB Q 1.41
pub fn parse_autoeq(name: &str, text: &str) -> Result<Correction, String> {
    let mut preamp = 0.0;
    let mut filters = vec![];
    for (ln, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks[0].eq_ignore_ascii_case("Preamp:") {
            preamp = toks.get(1).and_then(|v| v.parse().ok()).ok_or(format!("linha {}: preamp inválido", ln + 1))?;
            continue;
        }
        if !toks[0].eq_ignore_ascii_case("Filter") {
            continue;
        }
        // Filter N: ON TYPE Fc X Hz [Gain Y dB] [Q Z]
        let enabled = toks.get(2).is_some_and(|s| s.eq_ignore_ascii_case("ON"));
        let kind = match toks.get(3).map(|s| s.to_ascii_uppercase()).as_deref() {
            Some("PK") | Some("PEQ") => FilterType::Peaking,
            Some("LSC") | Some("LS") | Some("LSQ") => FilterType::Lowshelf,
            Some("HSC") | Some("HS") | Some("HSQ") => FilterType::Highshelf,
            Some("LP") | Some("LPQ") => FilterType::Lowpass,
            Some("HP") | Some("HPQ") => FilterType::Highpass,
            Some("NO") => FilterType::Notch,
            Some("BP") => FilterType::Bandpass,
            Some("AP") => FilterType::Allpass,
            Some(other) => return Err(format!("linha {}: tipo de filtro não suportado: {other}", ln + 1)),
            None => return Err(format!("linha {}: filtro incompleto", ln + 1)),
        };
        let value_after = |key: &str| -> Option<f64> {
            toks.iter().position(|t| t.eq_ignore_ascii_case(key)).and_then(|i| toks.get(i + 1)).and_then(|v| v.parse().ok())
        };
        let freq = value_after("Fc").ok_or(format!("linha {}: sem Fc", ln + 1))?;
        let gain_db = value_after("Gain").unwrap_or(0.0);
        // Shelves do AutoEQ usam Q 0.71 quando não informado.
        let q = value_after("Q").unwrap_or(0.71);
        filters.push(Band { kind, freq, gain_db, q, enabled });
    }
    if filters.is_empty() {
        return Err("nenhum filtro encontrado (esperado o formato ParametricEQ.txt do AutoEQ)".into());
    }
    Ok(Correction { name: name.to_owned(), preamp_db: preamp, filters, enabled: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTOEQ: &str = "Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.71\nFilter 2: ON PK Fc 2000 Hz Gain -3.1 dB Q 1.41\nFilter 3: OFF HSC Fc 10000 Hz Gain 2 dB Q 0.7\n";

    #[test]
    fn autoeq() {
        let c = parse_autoeq("HD650", AUTOEQ).unwrap();
        assert_eq!(c.preamp_db, -6.2);
        assert_eq!(c.filters.len(), 3);
        assert_eq!(c.filters[0].kind, FilterType::Lowshelf);
        assert_eq!(c.filters[1], Band { kind: FilterType::Peaking, freq: 2000.0, gain_db: -3.1, q: 1.41, enabled: true });
        assert!(!c.filters[2].enabled);
        assert!(parse_autoeq("x", "bobagem").is_err());
    }

    #[test]
    fn conversao() {
        let mut p = Preset { preamp_db: -2.0, ..Preset::default() };
        p.filters.push(Band { kind: FilterType::Peaking, freq: 1000.0, gain_db: 3.0, q: 1.0, enabled: true });
        p.filters.push(Band { kind: FilterType::Lowpass, freq: 18000.0, gain_db: 9.0, q: 0.7, enabled: true });
        p.filters.push(Band { kind: FilterType::Peaking, freq: 50.0, gain_db: 9.0, q: 0.7, enabled: false });
        p.correction = Some(parse_autoeq("HD650", AUTOEQ).unwrap());
        let cfg = to_camilla(&p, &Devices::default(), true);
        let names: Vec<_> = cfg["pipeline"][0]["names"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["preamp", "corr_0", "corr_1", "eq_0", "eq_1"]);
        assert_eq!(cfg["pipeline"][1]["names"], json!(["limiter"]));
        assert!((cfg["filters"]["preamp"]["parameters"]["gain"].as_f64().unwrap() + 8.2).abs() < 1e-9);
        assert!(cfg["filters"]["eq_1"]["parameters"].get("gain").is_none(), "Lowpass não leva gain");
        // Bypass: só o limiter.
        let off = to_camilla(&p, &Devices::default(), false);
        assert_eq!(off["pipeline"], json!([{ "type": "Filter", "channels": [0, 1], "names": ["limiter"] }]));
    }

    #[test]
    fn eq_so_no_centro_ou_nas_laterais() {
        let mut p = Preset { preamp_db: -2.0, eq_target: EqTarget::Side, ..Preset::default() };
        let steps = |p: &Preset| to_camilla(p, &Devices::default(), true)["pipeline"].as_array().unwrap().clone();
        assert!(steps(&p).iter().all(|s| s["type"] != "Mixer"), "sem bandas não há o que converter");
        p.filters.push(Band { kind: FilterType::Peaking, freq: 1000.0, gain_db: 3.0, q: 1.0, enabled: true });
        let s = steps(&p);
        assert_eq!((&s[0]["names"], &s[0]["channels"]), (&json!(["preamp"]), &json!([0, 1])));
        assert_eq!((&s[1]["name"], &s[2]["channels"], &s[2]["names"], &s[3]["name"]), (&json!("ms_in"), &json!([1]), &json!(["eq_0"]), &json!("ms_out")));
        p.eq_target = EqTarget::Mid;
        assert_eq!(steps(&p)[2]["channels"], json!([0]));
    }

    /// 27/12/2026: um filtro fora do que a saída alcança fazia o CamillaDSP recusar tudo, e o som parava.
    #[test]
    fn filtro_fora_do_alcance_fica_de_fora() {
        let band = |freq, q| Band { kind: FilterType::Peaking, freq, gain_db: 3.0, q, enabled: true };
        let p = Preset { filters: vec![band(1000.0, 1.0), band(10000.0, 1.0), band(0.0, 1.0), band(500.0, 0.0), band(f64::NAN, 1.0)], ..Default::default() };
        let on = |rate| playable(&p, rate).filters.iter().map(|b| b.enabled).collect::<Vec<_>>();
        assert_eq!(on(48000.0), [true, true, false, false, false]);
        // Fone em modo de chamada.
        assert_eq!(on(16000.0), [true, false, false, false, false]);
    }

    /// Valida as configs geradas com o próprio camilladsp.exe (`-c`), se o binário estiver presente.
    #[test]
    fn camilladsp_aceita() {
        let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/camilladsp-x86_64-pc-windows-msvc.exe");
        if !bin.exists() {
            eprintln!("camilladsp.exe ausente: teste pulado");
            return;
        }
        let mut p = Preset::default();
        for (kind, gain) in [
            (FilterType::Peaking, 3.0), (FilterType::Lowshelf, 2.0), (FilterType::Highshelf, -2.0), (FilterType::Lowpass, 0.0),
            (FilterType::Highpass, 0.0), (FilterType::Notch, 0.0), (FilterType::Bandpass, 0.0), (FilterType::Allpass, 0.0),
        ] {
            p.filters.push(Band { kind, freq: 1000.0, gain_db: gain, q: 0.7, enabled: true });
        }
        // Arquivo real do AutoEQ (HD 650, oratory1990): 10 filtros, preamp -6.1 dB.
        let real = parse_autoeq("HD 650", include_str!("testdata/Sennheiser HD 650 ParametricEQ.txt")).unwrap();
        assert_eq!(real.filters.len(), 10);
        assert_eq!(real.preamp_db, -6.1);
        assert_eq!(real.filters[0].kind, FilterType::Lowshelf);
        assert_eq!(real.filters[5].kind, FilterType::Highshelf);
        p.correction = Some(real);
        let mut nada = Preset::default();
        nada.limiter.enabled = false;
        let mut xf = p.clone();
        xf.crossfeed.enabled = true;
        let mut race = p.clone();
        race.ambiophonics.enabled = true;
        let mut so_race = Preset::default();
        so_race.ambiophonics.enabled = true;
        so_race.limiter.enabled = false;
        let mut tudo = race.clone();
        tudo.channels = Channels { balance: -0.3, mono: false, swap: true, invert_left: true, invert_right: false, delay_left_ms: 0.5, delay_right_ms: 0.0 };
        tudo.protection = Protection { enabled: true, subsonic_hz: 25.0, ultrasonic_hz: 20000.0 };
        tudo.loudness.enabled = true;
        let mut mono = Preset::default();
        mono.channels.mono = true;
        let mut meio = p.clone();
        meio.eq_target = EqTarget::Mid;
        let mut lados = p.clone();
        lados.correction = None;
        lados.preamp_db = 0.0;
        lados.eq_target = EqTarget::Side;
        let d = Devices::default();
        let piped = Devices { piped: true, ..Devices::default() };
        let cfgs = [to_camilla(&meio, &d, true), to_camilla(&lados, &d, true), to_camilla(&tudo, &piped, true), to_camilla(&tudo, &d, true), to_camilla(&mono, &d, true), to_camilla(&p, &d, true), to_camilla(&nada, &d, true), to_camilla(&xf, &d, true), to_camilla(&race, &d, true), to_camilla(&so_race, &d, true)];
        for (i, cfg) in cfgs.iter().enumerate() {
            let f = std::env::temp_dir().join(format!("sintron_test_{i}.yml"));
            std::fs::write(&f, cfg.to_string()).unwrap();
            let out = std::process::Command::new(&bin).arg("-c").arg(&f).output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
            assert!(text.contains("Config is valid"), "config {i} recusada: {text}");
        }
    }
}
