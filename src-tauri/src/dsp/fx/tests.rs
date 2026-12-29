use super::*;
use crate::dsp::preset::{Band, FilterType};

const FS: f64 = 48000.0;

fn tone(freq: f64, amp: f64, secs: f64) -> Vec<[f64; 2]> {
    (0..(secs * FS) as usize).map(|n| [amp * (2.0 * PI * freq * n as f64 / FS).sin(); 2]).collect()
}
fn play(x: &[[f64; 2]], fx: &Effects) -> Vec<[f64; 2]> {
    let mut c = Chain::new(FS);
    x.iter().map(|s| c.run(*s, fx, &Ambiophonics::default())).collect()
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
    // São +17 dB só de graves: aqui o nível é livre, quem segura é o limiter, e nada pode ser cortado na saída.
    let y = play(&music(6.0), &fx);
    let peak = y.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(peak < 10.0, "pico {peak}");
    let h = heard(&loud_music(4.0), &stage::Job { fx, ..Default::default() });
    assert!(h.clipped < 0.01, "{:.3}% cortado", h.clipped);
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

/// 23/12/2026: com 432 Hz a música parecia dar aceleradas. Os pulos iam até 58 ms e caíam em cima das batidas
/// (neste som, uma sumia e as outras mudavam de lugar em até 32 ms).
#[test]
fn afinacao_432_nao_mexe_nas_batidas() {
    let beats: Vec<usize> = (0..110).map(|i| 24000 + i * 12000).collect();
    let s = |f: f64, n: usize| (2.0 * PI * f * n as f64 / FS).sin();
    let mut x: Vec<_> = (0..beats[109] + 24000).map(|n| [0.2 * s(41.2, n) + 0.08 * (s(220.0, n) + s(277.2, n) + s(329.6, n)); 2]).collect();
    for b in &beats {
        for k in 0..1500 {
            let v = 0.6 * (-(k as f64) / 250.0).exp() * s(5000.0, k);
            x[b + k] = x[b + k].map(|a| a + v);
        }
    }
    let y = play(&x, &Effects { a432: true, ..Default::default() });
    // Ataque: agudo forte depois de pelo menos 300 amostras de calma.
    let (mut heard, mut last) = (vec![], 0);
    for n in 2..y.len() {
        if (y[n][0] - 2.0 * y[n - 1][0] + y[n - 2][0]).abs() > 0.08 {
            if n - last > 300 {
                heard.push(n);
            }
            last = n;
        }
    }
    assert_eq!(heard.len(), beats.len(), "batida sumiu ou dobrou");
    // O primeiro segundo é o efeito entrando.
    let late: Vec<f64> = heard.iter().zip(&beats).skip(4).map(|(h, b)| (*h as f64 - *b as f64) / 48.0).collect();
    let worst = late.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    assert!(worst < 20.0, "batida fora de hora em {worst:.1} ms");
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
            let y = c.run(*s, fx, &Ambiophonics::default());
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

/// Volume percebido de uma música típica com o efeito, em relação a sem ele: ruído rosa filtrado por K
/// (como no EBU R128), laterais 10 dB abaixo do centro.
fn loudness(run: &mut dyn FnMut([f64; 2]) -> [f64; 2]) -> f64 {
    let mut seed = 1u64;
    let mut noise = [Lp::new(60.0, FS), Lp::new(60.0, FS)];
    let mut mids = [Lp::new(900.0, FS), Lp::new(900.0, FS)];
    let mut k: [[Bq; 2]; 4] = std::array::from_fn(|_| [Bq::new(Kind::HighShelf(4.0), 1700.0, 0.7, FS), Bq::new(Kind::High, 38.0, 0.5, FS)]);
    let (mut a, mut b) = (0.0, 0.0);
    for n in 0..(8.0 * FS) as usize {
        // Soma de filtros de 1 polo sobre ruído branco: cai ~3 dB por oitava.
        let v = [0, 1].map(|i: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let w = (seed >> 33) as f64 / (1u64 << 31) as f64 * 2.0 - 1.0;
            4.0 * noise[i].run(w) + 0.8 * mids[i].run(w) + 0.12 * w
        });
        let x = [0.2 * (v[0] + 0.316 * v[1]), 0.2 * (v[0] - 0.316 * v[1])];
        let y = run(x);
        let w = [x[0], x[1], y[0], y[1]];
        let p: [f64; 4] = std::array::from_fn(|i| { let [s, h] = &mut k[i]; h.run(s.run(w[i])).powi(2) });
        if n > 48000 {
            a += p[0] + p[1];
            b += p[2] + p[3];
        }
    }
    10.0 * (b / a).log10()
}

/// 23/12/2026: o R.A.C.E. tocava ~9 dB mais baixo que o do Vértice e os ambientes, 2 a 4 dB abaixo da música
/// original. Mais baixo sempre parece pior.
#[test]
fn efeito_espacial_nao_muda_o_volume() {
    let off = Ambiophonics::default();
    for space in [Space::Wide, Space::Room, Space::Orbit, Space::Surround, Space::Theater, Space::Holographic] {
        let (fx, mut c) = (Effects { space, space_amount: 100.0, ..Default::default() }, Chain::new(FS));
        let l = loudness(&mut |x| c.run(x, &fx, &off));
        assert!(l.abs() < 1.0, "{space:?}: {l:+.1} dB");
    }
    for (attenuation_db, low_hz, high_hz) in [(3.0, 250.0, 5000.0), (2.0, 100.0, 12000.0), (6.0, 300.0, 4000.0)] {
        let race = Ambiophonics { enabled: true, delay_us: 70.0, attenuation_db, low_hz, high_hz };
        let mut c = Chain::new(FS);
        let l = loudness(&mut |x| c.run(x, &Effects::default(), &race));
        assert!(l.abs() < 1.5, "R.A.C.E. {attenuation_db} dB: {l:+.1} dB");
    }
}

/// O processamento ao vivo é a mesma recursão que a tela descreve.
#[test]
fn race_ao_vivo_igual_ao_calculado() {
    let race = Ambiophonics { enabled: true, ..Default::default() };
    let (same, cross, _) = crate::dsp::spatial::race_impulse(&race, FS);
    let mut c = Chain::new(FS);
    for _ in 0..48000 {
        c.run([0.0; 2], &Effects::default(), &race);
    }
    let g = db(race_gain(&race, FS));
    for n in 0..200 {
        let y = c.run([if n == 0 { 1.0 } else { 0.0 }, 0.0], &Effects::default(), &race);
        assert!((y[0] - g * same[n]).abs() < 1e-6 && (y[1] - g * cross[n]).abs() < 1e-6, "amostra {n}: {y:?}");
    }
}

/// Música alta de hoje: bumbo, baixo, chimbal e uma base cheia, já comprimida até perto de 0 dBFS.
fn loud_music(secs: f64) -> Vec<[f64; 2]> {
    let mut seed = 7u64;
    let mut soft = Lp::new(1500.0, FS);
    let mut low = Lp::new(60.0, FS);
    (0..(secs * FS) as usize)
        .map(|n| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let w = (seed >> 33) as f64 / (1u64 << 31) as f64 * 2.0 - 1.0;
            let t = n as f64 / FS;
            let s = |f: f64| (2.0 * PI * f * t).sin();
            let (beat, off) = (t % 0.5, (t + 0.25) % 0.5);
            let kick = 1.1 * (-beat * 14.0).exp() * (2.0 * PI * (50.0 * beat + 1.2 * (1.0 - (-beat * 40.0).exp()))).sin();
            let bass = 0.35 * s(55.0) * (1.0 - (-beat * 12.0).exp());
            let hat = 0.5 * (-off * 45.0).exp() * w;
            let body = 0.18 * (s(220.0) + s(330.0) + s(440.0) + 0.7 * s(1320.0) + 0.5 * s(2640.0)) + 2.5 * low.run(w) + 0.5 * soft.run(w);
            let side = 0.12 * (s(523.0) + s(3100.0));
            [body + side, body - side].map(|b| 0.98 * (1.25 * (kick + bass + hat + b)).tanh())
        })
        .collect()
}

/// As curvas prontas da tela (src/dsp.ts): o teste acompanha o que o usuário recebe.
fn curves() -> Vec<(String, Vec<Band>)> {
    let v: Vec<_> = include_str!("../../../../src/dsp.ts")
        .lines()
        .filter_map(|l| l.strip_prefix("  \"")?.strip_suffix("],")?.split_once("\": ["))
        .map(|(name, gains)| {
            let gains: Vec<f64> = gains.split(',').map(|g| g.trim().parse().unwrap()).collect();
            assert_eq!(gains.len(), 10, "{name}");
            let band = |(i, gain_db)| Band { kind: FilterType::Peaking, freq: 31.25 * 2f64.powi(i as i32), gain_db, q: 1.25, enabled: true };
            (name.to_owned(), gains.into_iter().enumerate().map(band).collect())
        })
        .collect();
    assert_eq!(v.len(), 24, "curvas");
    v
}

/// O caminho inteiro até a saída, com o corte final do CamillaDSP.
struct Heard {
    /// % das amostras cortadas.
    clipped: f64,
    /// Quanto o volume de tudo balança por causa do limiter (dB, entre os 5% mais altos e os 5% mais baixos).
    pumping: f64,
    /// Redução típica (dB).
    lower: f64,
}
fn heard(x: &[[f64; 2]], job: &stage::Job) -> Heard {
    let (mut c, mut m, mut real, mut l) = (Chain::new(FS), limit::Meter::new(FS), limit::Meter::new(FS), limit::Limit::new(FS));
    m.set(&job.after);
    real.set(&job.after);
    let mut out = limit::Meter::new(FS);
    out.set(&limit::After { limit: true, ..job.after.clone() });
    let on = job.active();
    let (mut clipped, mut gains, mut total) = (0, vec![], 0);
    let mut line = std::collections::VecDeque::from(vec![[0.0f64; 2]; 96]);
    for (n, s) in x.iter().enumerate() {
        let y = if on {
            let y = c.run(*s, &job.fx, &job.race);
            line.push_back(y);
            let before = line.pop_front().unwrap();
            let z = l.run(y, m.peak(y));
            l.check(real.peak(z));
            if n > 2 * FS as usize && n % 48 == 0 && before[0].abs() > 0.01 {
                gains.push(-20.0 * (z[0] / before[0]).log10());
            }
            z
        } else {
            *s
        };
        let peak = out.peak(y);
        if n > 2 * FS as usize {
            total += 1;
            clipped += (peak > db(-0.1)) as usize;
        }
    }
    gains.sort_by(f64::total_cmp);
    let at = |p: f64| if gains.is_empty() { 0.0 } else { gains[(p * (gains.len() - 1) as f64) as usize] };
    Heard { clipped: 100.0 * clipped as f64 / total as f64, pumping: at(0.95) - at(0.05), lower: at(0.5) }
}

/// 27/12/2026: comparando com o Vértice. Com o volume no máximo, a música inteira afundava ~2,5 dB a cada batida
/// (limiter), e a pré-amplificação e os passa-alta nem passavam pelo limiter: até 44% das amostras cortadas.
#[test]
fn nada_corta_a_onda_nem_balanca_o_volume() {
    let x = loud_music(5.0);
    let mut jobs: Vec<(String, stage::Job)> = vec![];
    let after = |eq: Vec<Band>| limit::After { eq, ..Default::default() };
    for (name, eq) in curves() {
        jobs.push((name, stage::Job { after: after(eq), ..Default::default() }));
    }
    let band = |kind, freq, gain_db, q| after(vec![Band { kind, freq, gain_db, q, enabled: true }]);
    jobs.push(("pré +6 dB".into(), stage::Job { after: limit::After { preamp_db: 6.0, ..Default::default() }, ..Default::default() }));
    jobs.push(("só corte".into(), stage::Job { after: band(FilterType::Peaking, 300.0, -6.0, 1.0), ..Default::default() }));
    jobs.push(("passa-alta".into(), stage::Job { after: band(FilterType::Highpass, 80.0, 0.0, 0.7), ..Default::default() }));
    let protection = crate::dsp::extras::Protection { enabled: true, subsonic_hz: 40.0, ultrasonic_hz: 18000.0 };
    jobs.push(("proteção".into(), stage::Job { after: limit::After { correction: crate::dsp::extras::protection_bands(&protection), ..Default::default() }, ..Default::default() }));
    for (name, fx) in all() {
        jobs.push((format!("{name} {:?} {:?}", fx.space, fx.saturation), stage::Job { fx, ..Default::default() }));
    }
    let race = Ambiophonics { enabled: true, delay_us: 145.0, low_hz: 150.0, ..Default::default() };
    jobs.push(("race".into(), stage::Job { race, ..Default::default() }));
    std::thread::scope(|s| {
        for part in jobs.chunks(jobs.len() / 4 + 1) {
            let x = &x;
            s.spawn(move || {
                for (name, job) in part {
                    let h = heard(x, job);
                    eprintln!("{name:28} cortado {:6.3}%  balanço {:4.1} dB  redução {:4.1} dB", h.clipped, h.pumping, h.lower);
                    assert!(job.active(), "{name} não passa pelo limiter");
                    assert!(h.clipped < 0.01, "{name}: {:.3}% cortado", h.clipped);
                    assert!(h.pumping < 2.0, "{name}: o volume balança {:.1} dB", h.pumping);
                    // Nunca abaixa mais que o maior reforço da curva (+11 dB no "Sub-grave de cinema").
                    assert!(h.lower < 11.0, "{name}: {:.1} dB mais baixo", h.lower);
                }
            });
        }
    });
}

/// Baixou o volume: a redução de antes some logo, em vez de a música subir aos poucos por 15 s.
#[test]
fn baixar_o_volume_solta_a_reducao() {
    let x = loud_music(6.0);
    let eq = vec![Band { kind: FilterType::Lowshelf, freq: 90.0, gain_db: 6.0, q: 0.7, enabled: true }];
    let (mut m, mut l) = (limit::Meter::new(FS), limit::Limit::new(FS));
    m.set(&limit::After { eq: eq.clone(), ..Default::default() });
    let mut last = 0.0;
    for (n, s) in x.iter().enumerate() {
        if n == 3 * FS as usize {
            assert!(last < 0.85, "deveria estar reduzindo: {last}");
            m.set(&limit::After { eq: eq.clone(), gain_db: -12.0, ..Default::default() });
            l.reset();
        }
        let y = l.run(*s, m.peak(*s));
        if n >= 96 && x[n - 96][0].abs() > 0.05 {
            last = y[0] / x[n - 96][0];
        }
    }
    assert!(last > 0.97, "ainda reduzido: {last}");
}

/// Reforçar os graves antes da saturação a transformava em distorção.
#[test]
fn saturacao_nao_cresce_com_o_reforco_de_graves() {
    let dirt = |bass_db: f64| {
        let y = play(&tone(60.0, 0.5, 2.0), &Effects { bass_db, saturation: Saturation::Triode, ..Default::default() });
        let y = &y[48000..];
        (level(y, 0, 120.0) + level(y, 0, 180.0)) / level(y, 0, 60.0)
    };
    let (flat, boosted) = (dirt(0.0), dirt(9.0));
    assert!(boosted < flat * 1.3, "harmônicos {flat:.3} → {boosted:.3}");
}

/// 27/12/2026: "Restaurar agudos" mudava o som em 0,2 dB e o teste antigo aceitava. Ligar um efeito tem de dar para ouvir.
#[test]
fn da_para_ouvir() {
    let x = loud_music(4.0);
    let soft: Vec<_> = x.iter().map(|s| s.map(|v| v * 0.25)).collect();
    for (name, fx) in all() {
        let change = |x: &Vec<[f64; 2]>| {
            let y = play(x, &fx);
            let d: Vec<_> = x.iter().zip(&y).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
            let r = |v: &[[f64; 2]]| (rms(&v[96000..], 0) + rms(&v[96000..], 1)) / 2.0;
            // Só os agudos, onde alguns efeitos agem.
            let high = |v: &[[f64; 2]]| {
                let mut h = Bq::new(Kind::High, 13000.0, 1.0, FS);
                let v: Vec<_> = v.iter().map(|s| [h.run(s[0]); 2]).collect();
                rms(&v[96000..], 0)
            };
            (20.0 * (r(&d) / r(x)).log10(), 20.0 * (high(&y) / high(x)).log10())
        };
        let ((loud, high), (quiet, _)) = (change(&x), change(&soft));
        eprintln!("{name:12} {:?}/{:?}: diferença {loud:5.1} dB alto, {quiet:5.1} dB baixo; agudos {high:+.1} dB", fx.space, fx.saturation);
        assert!(quiet > -26.0 || high.abs() > 1.0 || name == "exciter", "{name} mal se ouve");
        assert!(high < 9.0, "{name}: agudos demais");
    }
}

/// 29/12/2026: com a música pausada o Sintron gastava um núcleo inteiro (31% do processador no computador de um usuário).
/// O som que some nos filtros virava números minúsculos, dezenas de vezes mais lentos de calcular.
#[test]
fn silencio_nao_gasta_mais_que_musica() {
    let race = Ambiophonics { enabled: true, ..Default::default() };
    let eq = vec![Band { kind: FilterType::Peaking, freq: 60.0, gain_db: 6.0, q: 1.0, enabled: true }; 5];
    // Os filtros rodam mesmo com o efeito desligado; estes três passam por todas as peças.
    let full = Effects { space: Space::Holographic, space_amount: 100.0, reverb: 60.0, air: true, dynamics: true, auto_gain: true, semitones: -3.0, saturation: Saturation::Tape, dac: Dac::Nos, ..Default::default() };
    let jobs = [
        ("neutro", stage::Job::default()),
        ("race e equalizador", stage::Job { race, after: limit::After { eq, ..Default::default() }, ..Default::default() }),
        ("tudo ligado", stage::Job { fx: full, ..Default::default() }),
    ];
    for (name, job) in jobs {
        let (mut c, mut m, mut l) = (Chain::new(FS), limit::Meter::new(FS), limit::Limit::new(FS));
        m.set(&job.after);
        let mut secs = |x: &[[f64; 2]]| {
            let t = std::time::Instant::now();
            for s in x {
                let y = c.run(*s, &job.fx, &job.race);
                let peak = m.peak(y);
                std::hint::black_box(l.run(y, peak));
            }
            t.elapsed().as_secs_f64()
        };
        // O melhor de três trechos: outro programa ocupando o computador não conta.
        let best = |secs: &mut dyn FnMut(&[[f64; 2]]) -> f64, x: &[[f64; 2]]| (0..3).map(|_| secs(x)).fold(f64::MAX, f64::min);
        let playing = best(&mut secs, &music(1.0));
        secs(&vec![[0.0; 2]; 25 * FS as usize]);
        let paused = best(&mut secs, &vec![[0.0; 2]; FS as usize]);
        assert!(paused < 4.0 * playing, "{name}: {:.0}x mais lento em silêncio", paused / playing);
    }
}
