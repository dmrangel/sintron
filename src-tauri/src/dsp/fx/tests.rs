use super::*;

const FS: f64 = 48000.0;

fn tone(freq: f64, amp: f64, secs: f64) -> Vec<[f64; 2]> {
    (0..(secs * FS) as usize).map(|n| [amp * (2.0 * PI * freq * n as f64 / FS).sin(); 2]).collect()
}
fn play(x: &[[f64; 2]], fx: &Effects) -> Vec<[f64; 2]> {
    let mut c = Chain::new(FS);
    x.iter().map(|s| c.run(*s, fx)).collect()
}
fn rms(y: &[[f64; 2]], ch: usize) -> f64 {
    (y.iter().map(|s| s[ch] * s[ch]).sum::<f64>() / y.len() as f64).sqrt()
}
/// Amplitude de uma frequência no trecho.
fn level(y: &[[f64; 2]], ch: usize, freq: f64) -> f64 {
    let (mut a, mut b) = (0.0, 0.0);
    for (n, s) in y.iter().enumerate() {
        let w = 2.0 * PI * freq * n as f64 / FS;
        a += s[ch] * w.cos();
        b += s[ch] * w.sin();
    }
    2.0 * (a * a + b * b).sqrt() / y.len() as f64
}
/// Música de mentira: três notas, estéreo, com ataques.
fn music(secs: f64) -> Vec<[f64; 2]> {
    (0..(secs * FS) as usize)
        .map(|n| {
            let t = n as f64 / FS;
            let e = (-(t % 0.5) * 6.0).exp();
            let s = |f: f64| (2.0 * PI * f * t).sin();
            [0.35 * e * (s(82.0) + s(440.0)) + 0.1 * s(3000.0), 0.35 * e * (s(82.0) + s(660.0)) + 0.1 * s(8000.0)]
        })
        .collect()
}
fn all() -> Vec<(&'static str, Effects)> {
    let d = Effects::default;
    let mut v = vec![
        ("graves", Effects { bass_db: 6.0, ..d() }),
        ("agudos", Effects { treble_db: 6.0, ..d() }),
        ("largura", Effects { width: 150.0, ..d() }),
        ("clareza", Effects { clarity: 100.0, ..d() }),
        ("exciter", Effects { exciter: true, ..d() }),
        ("pultec", Effects { pultec: true, ..d() }),
        ("ambiência", Effects { reverb: 60.0, ..d() }),
        ("ar", Effects { air: true, ..d() }),
        ("dinâmica", Effects { dynamics: true, ..d() }),
        ("auto-gain", Effects { auto_gain: true, ..d() }),
        ("tom", Effects { semitones: -3.0, ..d() }),
        ("432", Effects { a432: true, ..d() }),
        ("nos", Effects { dac: Dac::Nos, ..d() }),
        ("fase mínima", Effects { dac: Dac::Minimum, ..d() }),
    ];
    for s in [Space::Wide, Space::Room, Space::Orbit, Space::Surround, Space::Theater, Space::Holographic] {
        v.push(("espaço", Effects { space: s, space_amount: 100.0, ..d() }));
    }
    for s in [Saturation::Triode, Saturation::Tape, Saturation::Transformer] {
        v.push(("saturação", Effects { saturation: s, ..d() }));
    }
    v
}

#[test]
fn neutro_nao_muda_nada() {
    let x = music(1.0);
    let y = play(&x, &Effects::default());
    let worst = x.iter().zip(&y).flat_map(|(a, b)| [(a[0] - b[0]).abs(), (a[1] - b[1]).abs()]).fold(0.0, f64::max);
    assert!(worst < 1e-9, "desvio de {worst}");
    assert!(!Effects::default().active());
    assert!(!Effects { space_amount: 10.0, ..Default::default() }.active());
    assert!(!Effects { space: Space::Room, space_amount: 0.0, ..Default::default() }.active());
}

#[test]
fn cada_efeito_muda_o_som_sem_explodir() {
    let x = music(4.0);
    for (name, fx) in all() {
        assert!(fx.active(), "{name} conta como ligado");
        let y = play(&x, &fx);
        assert!(y.iter().all(|s| s[0].is_finite() && s[1].is_finite()), "{name}: valor inválido");
        let peak = y.iter().flat_map(|s| [s[0].abs(), s[1].abs()]).fold(0.0, f64::max);
        assert!(peak < 3.0, "{name}: pico de {peak}");
        let diff: Vec<_> = x.iter().zip(&y).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
        assert!(rms(&diff[48000..], 0) + rms(&diff[48000..], 1) > 2e-4, "{name} não mudou o som");
        // Ninguém dispara nem some: a música continua perto do volume original.
        let g = 20.0 * ((rms(&y, 0) + rms(&y, 1)) / (rms(&x, 0) + rms(&x, 1))).log10();
        assert!(g.abs() < 7.0, "{name}: volume mudou {g:.1} dB");
        eprintln!("{name:12} {:?}/{:?}: pico {peak:.2}, volume {g:+.1} dB", fx.space, fx.saturation);
    }
}

#[test]
fn silencio_continua_silencio() {
    for (name, fx) in all() {
        let mut x = music(0.5);
        x.extend(vec![[0.0; 2]; (8.0 * FS) as usize]);
        let y = play(&x, &fx);
        let end = rms(&y[y.len() - 4800..], 0);
        assert!(end < 1e-5, "{name}: sobrou {end} depois de 8 s");
    }
}

#[test]
fn tudo_junto_nao_explode() {
    let fx = Effects {
        space: Space::Theater, space_amount: 100.0, width: 200.0, bass_db: 12.0, treble_db: 12.0, clarity: 100.0, exciter: true, pultec: true,
        reverb: 100.0, saturation: Saturation::Triode, dac: Dac::Nos, air: true, dynamics: true, auto_gain: true, semitones: 5.0, a432: true,
    };
    let y = play(&music(6.0), &fx);
    assert!(y.iter().all(|s| s[0].abs() < 4.0 && s[1].abs() < 4.0));
}

#[test]
fn tom_muda_a_nota_e_nao_o_volume() {
    let x = tone(1000.0, 0.5, 4.0);
    for (semitones, a432, want) in [(12.0, false, 2000.0), (-12.0, false, 500.0), (4.0, false, 1259.92), (0.0, true, 981.818)] {
        let y = play(&x, &Effects { semitones, a432, ..Default::default() });
        let y = &y[48000..];
        // Trechos curtos: as emendas trocam a fase da onda, não a nota.
        let l = y.chunks_exact(2400).map(|c| level(c, 0, want)).sum::<f64>() / (y.len() / 2400) as f64;
        assert!((l - 0.5).abs() < 0.04, "{semitones} st, 432 {a432}: nível {l:.3} em {want} Hz");
        assert!((rms(y, 0) - 0.3535).abs() < 0.015, "{semitones} st: volume {}", rms(y, 0));
    }
}

#[test]
fn saturacao_deixa_o_som_baixo_em_paz() {
    for s in [Saturation::Triode, Saturation::Tape, Saturation::Transformer] {
        let fx = Effects { saturation: s, ..Default::default() };
        let h = |amp: f64| {
            let y = play(&tone(100.0, amp, 2.0), &fx);
            let y = &y[48000..];
            (level(y, 0, 100.0) / amp, (level(y, 0, 200.0) + level(y, 0, 300.0)) / amp)
        };
        let ((g, quiet), (_, loud)) = (h(0.01), h(0.8));
        assert!((g - 1.0).abs() < 0.12, "{s:?}: ganho {g}");
        assert!(quiet < 0.01 && loud > 0.02, "{s:?}: harmônicos {quiet:.4} baixo, {loud:.4} alto");
    }
}

#[test]
fn largura_zero_vira_mono_e_grave_fica_no_centro() {
    let y = play(&music(1.0), &Effects { width: 0.0, ..Default::default() });
    assert!(y[24000..].iter().all(|s| (s[0] - s[1]).abs() < 1e-3));
    // Um grave só de um lado não cresce ao alargar.
    let x: Vec<_> = tone(40.0, 0.5, 1.0).iter().map(|s| [s[0], -s[0]]).collect();
    let y = play(&x, &Effects { width: 200.0, ..Default::default() });
    assert!(rms(&y[24000..], 0) / rms(&x[24000..], 0) < 1.45);
}

#[test]
fn auto_gain_aproxima_musicas_de_volumes_diferentes() {
    let fx = Effects { auto_gain: true, ..Default::default() };
    let end = |amp: f64| {
        let y = play(&tone(1000.0, amp, 20.0), &fx);
        rms(&y[y.len() - 48000..], 0)
    };
    let (soft, loud) = (end(0.13), end(0.4));
    assert!((20.0 * (loud / soft).log10()).abs() < 1.0, "{soft} e {loud}");
}

#[test]
fn orbita_anda_de_um_ouvido_ao_outro() {
    let y = play(&tone(1000.0, 0.3, 9.0), &Effects { space: Space::Orbit, space_amount: 100.0, ..Default::default() });
    let ratio = |t: f64| { let y = &y[(t * FS) as usize..][..4800]; rms(y, 0) / rms(y, 1) };
    assert!(ratio(2.0) < 0.6 && ratio(6.0) > 1.6, "{} e {}", ratio(2.0), ratio(6.0));
}

/// Trocar tudo com a música tocando não pode dar estalo: nenhum degrau maior que os da própria onda.
#[test]
fn trocar_efeitos_nao_estala() {
    let x = tone(200.0, 0.4, 0.5);
    let mut c = Chain::new(FS);
    let (mut last, mut worst) = ([0.0; 2], (0.0f64, ""));
    let mut list = vec![("neutro", Effects::default())];
    list.extend(all().into_iter().filter(|(n, _)| !matches!(*n, "tom" | "432")));
    list.push(("neutro", Effects::default()));
    for (k, (name, fx)) in list.iter().enumerate() {
        for (n, s) in x.iter().enumerate() {
            let y = c.run(*s, fx);
            let step = (y[0] - last[0]).abs();
            if step > worst.0 && !(k == 0 && n < 100) {
                worst = (step, name);
            }
            last = y;
        }
    }
    // Um seno de 200 Hz a 0,4 anda no máximo 0,0105 por amostra; com +6 dB, 0,021.
    assert!(worst.0 < 0.03, "degrau de {} em {}", worst.0, worst.1);
}

#[test]
fn preset_antigo_abre_com_os_efeitos_desligados() {
    let fx: Effects = serde_json::from_str(r#"{ "reverb": 30 }"#).unwrap();
    assert_eq!(fx, Effects { reverb: 30.0, ..Default::default() });
}

/// Quantas vezes mais rápido que o tempo real (só para conferir: cargo test --release velocidade -- --ignored --nocapture).
#[test]
#[ignore]
fn velocidade() {
    let x = music(20.0);
    let fx = Effects { semitones: 3.0, reverb: 50.0, space: Space::Holographic, saturation: Saturation::Tape, air: true, clarity: 50.0, ..Default::default() };
    let t = std::time::Instant::now();
    let y = play(&x, &fx);
    eprintln!("{:.0}x o tempo real ({})", 20.0 / t.elapsed().as_secs_f64(), y.len());
}
