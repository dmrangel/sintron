//! Cada controle da tela, medido na saída do CamillaDSP de verdade: tons por arquivo, sem tocar nada.
//! cargo test de_verdade -- --ignored --nocapture (precisa do binário em src-tauri/binaries)

use super::extras::*;
use super::preset::*;
use super::spatial::Crossfeed;
use serde_json::json;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

const FS: f64 = 48000.0;
/// Notas de teste, as mesmas nos dois canais.
const TONES: [f64; 6] = [10.0, 30.0, 100.0, 1000.0, 5000.0, 12000.0];

/// Nível (dB) e fase de cada nota, por canal. `input`: ganho da entrada em cada canal.
fn measure(p: &Preset, percent: f64, input: [f64; 2]) -> [[(f64, f64); 6]; 2] {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("sintron-real-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |n: &str| dir.join(n).to_string_lossy().replace('\\', "/");
    let wave = |n: usize| TONES.iter().map(|f| 0.02 * (2.0 * PI * f * n as f64 / FS).sin()).sum::<f64>();
    let raw: Vec<u8> = (0..192000).flat_map(|n| input.map(|g| ((g * wave(n)) as f32).to_le_bytes()).concat()).collect();
    std::fs::write(file("in.raw"), raw).unwrap();
    let mut cfg = to_camilla(p, &Devices::default(), true);
    let d = cfg["devices"].as_object_mut().unwrap();
    d.remove("resampler");
    d.remove("capture_samplerate");
    d["enable_rate_adjust"] = json!(false);
    d["capture"] = json!({ "type": "RawFile", "channels": 2, "filename": file("in.raw"), "format": "F32_LE" });
    d["playback"] = json!({ "type": "File", "channels": 2, "filename": file("out.raw"), "format": "F32_LE" });
    std::fs::write(file("c.json"), cfg.to_string()).unwrap();
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/camilladsp-x86_64-pc-windows-msvc.exe");
    let out = std::process::Command::new(bin).arg(format!("--gain={}", percent_to_db(percent))).arg(file("c.json")).output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let y: Vec<[f64; 2]> = std::fs::read(file("out.raw")).unwrap().chunks_exact(8).map(|b| [0, 4].map(|i| f32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as f64)).collect();
    std::fs::remove_dir_all(dir).unwrap();
    std::array::from_fn(|ch| {
        TONES.map(|f| {
            let (mut a, mut b) = (0.0, 0.0);
            // 2 s inteiros a partir de 1 s: cabe um número exato de voltas de cada nota.
            for (n, v) in y[48000..144000].iter().enumerate() {
                let w = 2.0 * PI * f * n as f64 / FS;
                a += v[ch] * w.sin() / 48000.0;
                b += v[ch] * w.cos() / 48000.0;
            }
            (20.0 * (a.hypot(b) / 0.02).max(1e-6).log10(), b.atan2(a))
        })
    })
}
fn db(p: &Preset, input: [f64; 2]) -> [[f64; 6]; 2] {
    let y = measure(p, 100.0, input).map(|c| c.map(|t| t.0));
    eprintln!("   esq {:6.1?}\n   dir {:6.1?}", y[0], y[1]);
    y
}
fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.6, "{what}: {a:.1} dB, esperado {b:.1}");
}
const OFF: f64 = -55.0;

#[test]
#[ignore]
fn canais_de_verdade() {
    let ch = |channels| Preset { channels, ..Default::default() };
    let d = Channels::default;
    eprintln!("nada");
    for c in db(&Preset::default(), [1.0; 2]) { c.iter().for_each(|v| near(*v, 0.0, "neutro")); }
    eprintln!("mono, som só na esquerda");
    for c in db(&ch(Channels { mono: true, ..d() }), [1.0, 0.0]) { near(c[3], -6.0, "mono"); }
    eprintln!("troca, som só na esquerda");
    let y = db(&ch(Channels { swap: true, ..d() }), [1.0, 0.0]);
    assert!(y[0][3] < OFF); near(y[1][3], 0.0, "troca");
    eprintln!("balanço todo à direita e metade à esquerda");
    let y = db(&ch(Channels { balance: 1.0, ..d() }), [1.0; 2]);
    assert!(y[0][3] < OFF); near(y[1][3], 0.0, "balanço");
    let y = db(&ch(Channels { balance: -0.5, ..d() }), [1.0; 2]);
    near(y[0][3], 0.0, "balanço"); near(y[1][3], -6.0, "balanço");
    let y = measure(&ch(Channels { invert_left: true, ..d() }), 100.0, [1.0; 2]);
    assert!((y[0][3].1.abs() - PI).abs() < 0.01 && y[1][3].1.abs() < 0.01, "fase: {:?}", (y[0][3], y[1][3]));
    // 1 ms de atraso numa nota de 100 Hz = um décimo de volta.
    let y = measure(&ch(Channels { delay_right_ms: 1.0, ..d() }), 100.0, [1.0; 2]);
    assert!(y[0][2].1.abs() < 0.01 && (y[1][2].1 + 0.2 * PI).abs() < 0.02, "atraso: {:?}", (y[0][2], y[1][2]));
    let y = measure(&Preset::default(), 50.0, [1.0; 2]);
    near(y[0][3].0, -12.0, "volume em 50%");
}

#[test]
#[ignore]
fn equalizador_de_verdade() {
    let band = |kind, freq, gain_db, q| Band { kind, freq, gain_db, q, enabled: true };
    let eq = |b: Band, eq_target| Preset { filters: vec![b], eq_target, ..Default::default() };
    use FilterType::*;
    // (filtro, nota onde medir, dB)
    for (b, at, want) in [
        (band(Peaking, 1000.0, 6.0, 1.0), 3, 6.0),
        (band(Lowshelf, 100.0, 6.0, 0.7), 2, 3.0),
        (band(Lowshelf, 300.0, 6.0, 0.7), 1, 6.0),
        (band(Highshelf, 2000.0, -6.0, 0.7), 5, -6.0),
        (band(Highpass, 100.0, 0.0, 0.707), 2, -3.0),
        (band(Lowpass, 5000.0, 0.0, 0.707), 4, -3.0),
        (band(Bandpass, 1000.0, 0.0, 1.0), 3, 0.0),
        (band(Allpass, 1000.0, 0.0, 1.0), 3, 0.0),
    ] {
        eprintln!("{:?} {} Hz", b.kind, b.freq);
        near(db(&eq(b.clone(), EqTarget::Stereo), [1.0; 2])[1][at], want, &format!("{:?}", b.kind));
    }
    eprintln!("notch");
    assert!(db(&eq(band(Notch, 1000.0, 0.0, 1.0), EqTarget::Stereo), [1.0; 2])[0][3] < -30.0);
    let b = band(Peaking, 1000.0, 6.0, 1.0);
    // Som igual nos dois lados = centro; invertido = laterais.
    for (t, center, sides) in [(EqTarget::Mid, 6.0, 0.0), (EqTarget::Side, 0.0, 6.0)] {
        eprintln!("{t:?}");
        near(db(&eq(b.clone(), t), [1.0; 2])[0][3], center, "centro");
        near(db(&eq(b.clone(), t), [1.0, -1.0])[1][3], sides, "laterais");
    }
    eprintln!("pré e correção");
    let c = Correction { name: "x".into(), preamp_db: -4.0, filters: vec![b.clone()], enabled: true };
    let y = db(&Preset { preamp_db: -3.0, correction: Some(c), eq_target: EqTarget::Side, ..eq(b, EqTarget::Side) }, [1.0; 2]);
    near(y[0][3], -1.0, "correção no centro"); near(y[0][1], -7.0, "pré");
}

#[test]
#[ignore]
fn protecao_loudness_e_crossfeed_de_verdade() {
    let y = |subsonic_hz, ultrasonic_hz| db(&Preset { protection: Protection { enabled: true, subsonic_hz, ultrasonic_hz }, ..Default::default() }, [1.0; 2])[0];
    eprintln!("subsônico 30 / ultrassônico 12000");
    let p = y(30.0, 12000.0);
    near(p[1], -3.0, "subsônico no corte"); near(p[5], -3.0, "ultrassônico no corte"); near(p[3], 0.0, "meio");
    assert!(p[0] < -35.0, "10 Hz: {}", p[0]);
    let loud = |enabled| Preset { loudness: Loudness { enabled, ..Default::default() }, ..Default::default() };
    for percent in [100.0, 60.0, 30.0] {
        let (off, on) = (measure(&loud(false), percent, [1.0; 2])[0], measure(&loud(true), percent, [1.0; 2])[0]);
        let d: Vec<_> = (0..6).map(|i| on[i].0 - off[i].0).collect();
        eprintln!("loudness em {percent}%: {d:4.1?}");
        let want = loudness_bands(&Loudness { enabled: true, ..Default::default() }, percent_to_db(percent));
        let want = |i: usize| want.get(i).map_or(0.0, |b| b.gain_db);
        assert!((d[0] - want(0)).abs() < 0.8 && d[3].abs() < 0.8 && (d[5] - want(1)).abs() < 0.8);
    }
    for (cutoff_hz, level_db) in [(700.0, 4.5), (650.0, 9.5)] {
        let p = Preset { crossfeed: Crossfeed { enabled: true, cutoff_hz, level_db }, ..Default::default() };
        eprintln!("crossfeed {level_db}: som só na esquerda e depois nos dois");
        let y = db(&p, [1.0, 0.0]);
        near(y[0][1] - y[1][1], level_db, "graves no outro ouvido");
        assert!(y[0][5] - y[1][5] > level_db + 8.0, "agudos vazam demais");
        let c = db(&p, [1.0; 2]);
        assert!(c[0].iter().all(|v| v.abs() < 1.6), "som do centro muda de volume");
    }
}

/// Correções publicadas pelo AutoEQ (MIT, github.com/jaakkopasanen/AutoEq): importa várias e, em algumas, confere se o que sai
/// do CamillaDSP é a curva que o próprio AutoEQ calculou. Precisa de internet.
#[test]
#[ignore]
fn autoeq_publicado_de_verdade() {
    const BASE: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results";
    let http = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap();
    let get = |url: &str| http.get(url).send().unwrap().error_for_status().unwrap().text().unwrap();
    let index = get(&format!("{BASE}/INDEX.md"));
    let all: Vec<&str> = index.lines().filter_map(|l| l.strip_prefix("- [")?.split_once("](./")?.1.rsplit_once(") by ").map(|x| x.0)).collect();
    assert!(all.len() > 5000, "{}", all.len());
    let some: Vec<_> = all.iter().step_by(all.len() / 24).collect();
    let mut measured = 0;
    for path in &some {
        let name = path.rsplit('/').next().unwrap();
        let text = get(&format!("{BASE}/{path}/{name}%20ParametricEQ.txt"));
        let c = parse_autoeq(name, &text).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(c.filters.len(), text.lines().filter(|l| l.starts_with("Filter")).count(), "{path}");
        assert!(c.preamp_db <= 0.0 && c.filters.iter().all(|b| b.enabled && b.freq > 0.0 && b.q > 0.0), "{path}");
        // Só parte das correções traz a curva calculada.
        let csv = http.get(format!("{BASE}/{path}/{name}.csv")).send().unwrap();
        if measured == 4 || !csv.status().is_success() {
            continue;
        }
        let csv = csv.text().unwrap();
        measured += 1;
        let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let head = lines.next().unwrap();
        let col = head.iter().position(|h| *h == "parametric_eq").unwrap();
        let curve: Vec<(f64, f64)> = lines.filter_map(|l| Some((l[0].parse().ok()?, l.get(col)?.parse().ok()?))).collect();
        let published = |f: f64| curve.iter().min_by(|a, b| (a.0 - f).abs().total_cmp(&(b.0 - f).abs())).unwrap().1;
        let preamp = c.preamp_db;
        let y = db(&Preset { correction: Some(c), ..Default::default() }, [1.0; 2])[0];
        eprintln!("{name}");
        // Só a forma: a curva publicada pode vir sem a pré-amplificação.
        let base = y[3] - published(1000.0);
        assert!((base - preamp).abs() < 0.7 || base.abs() < 0.7, "{path}: nível {base:.1}, preamp {preamp}");
        for (i, f) in TONES.iter().enumerate().skip(1) {
            near(y[i], published(*f) + base, &format!("{path} em {f} Hz"));
        }
    }
    assert!(measured > 1, "só {measured} com a curva publicada");
}

/// 27/12/2026: um número fora do que a saída alcança derrubava o preset inteiro, e o som.
#[test]
#[ignore]
fn valor_fora_do_alcance_nao_derruba_o_som_de_verdade() {
    let band = |kind, freq, q| Band { kind, freq, gain_db: 6.0, q, enabled: true };
    use FilterType::*;
    let p = Preset {
        filters: vec![band(Peaking, 1000.0, 1.0), band(Peaking, 0.0, 1.0), band(Highshelf, 30000.0, 1.0), band(Lowpass, 24000.0, 0.7), band(Peaking, 500.0, 0.0), band(Peaking, -5.0, -1.0)],
        protection: Protection { enabled: true, subsonic_hz: -3.0, ultrasonic_hz: 24000.0 },
        ..Default::default()
    };
    near(db(&p, [1.0; 2])[0][3], 6.0, "a banda boa continua");
    // As taxas de fones em modo de chamada também.
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/camilladsp-x86_64-pc-windows-msvc.exe");
    let extremes = Preset { filters: [10.0, 1000.0, 16000.0, 22000.0].map(|f| band(Peaking, f, 20.0)).to_vec(), protection: Protection { enabled: true, subsonic_hz: 200.0, ultrasonic_hz: 23000.0 }, ..Default::default() };
    for samplerate in [8000, 16000, 32000, 44100, 96000, 192000] {
        let f = std::env::temp_dir().join(format!("sintron-taxa-{samplerate}.json"));
        std::fs::write(&f, to_camilla(&extremes, &Devices { samplerate, ..Default::default() }, true).to_string()).unwrap();
        let out = std::process::Command::new(&bin).arg("-c").arg(&f).output().unwrap();
        assert!(out.status.success(), "{samplerate} Hz: {}", String::from_utf8_lossy(&out.stdout));
        std::fs::remove_file(f).unwrap();
    }
}
