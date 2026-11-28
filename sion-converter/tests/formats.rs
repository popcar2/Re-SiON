//! End-to-end checks of the non-MIDI readers on small files built here: the right notes come out, and the
//! written MML sounds identical to the plain one.

use sion_converter::{convert, Options};

fn render(mml: &str, secs: usize) -> Vec<f32> { sion_converter::render(mml, secs as f64) }

fn check(data: &[u8]) -> sion_converter::Converted { check_with(data, &Options::default()) }

fn check_with(data: &[u8], opt: &Options) -> sion_converter::Converted {
    let out = convert(data, opt).unwrap();
    assert_eq!(render(&out.plain, 60), render(&out.mml, 60), "written MML must sound like the plain conversion");
    out
}

/// A VGM 1.71 file: header clock fields, then the commands.
fn vgm(clocks: &[(usize, u32)], body: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 0x100];
    h[..4].copy_from_slice(b"Vgm ");
    h[8..12].copy_from_slice(&0x171u32.to_le_bytes());
    h[0x34..0x38].copy_from_slice(&(0x100u32 - 0x34).to_le_bytes());
    for &(o, v) in clocks { h[o..o + 4].copy_from_slice(&v.to_le_bytes()) }
    h.extend_from_slice(body);
    h.push(0x66);
    let n = h.len() as u32 - 4;
    h[4..8].copy_from_slice(&n.to_le_bytes());
    h
}

const SCALE: [f64; 5] = [261.63, 329.63, 392.0, 440.0, 523.25];
const WAIT: u8 = 0x62; // one 60 Hz frame

fn frames(b: &mut Vec<u8>, n: usize) { b.extend(std::iter::repeat_n(WAIT, n)) }

/// The notes (with octaves) of the first track of the plain MML.
fn notes(plain: &str, track: usize) -> Vec<String> {
    let t = plain.split(";\n").filter(|t| !t.starts_with('#')).nth(track).unwrap();
    let (mut out, b) = (vec![], t.as_bytes());
    for i in 0..b.len() {
        if b[i] == b'o' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            let mut j = i + 2;
            while b.get(j).is_some_and(u8::is_ascii_digit) { j += 1 }
            let mut n = String::from_utf8(b[i + 1..j + 1].to_vec()).unwrap();
            if matches!(b.get(j + 1), Some(b'+')) { n.push('+') }
            out.push(n);
        }
    }
    out
}

#[test]
fn nes_apu() {
    let mut b = vec![0xb4, 0x15, 0x0f];
    for f in SCALE {
        let t = (1789773.0 / (16.0 * f)).round() as u32 - 1;
        b.extend([0xb4, 0, 0xbf, 0xb4, 2, t as u8, 0xb4, 3, (t >> 8) as u8 | 0xf8]);
        frames(&mut b, 12);
        b.extend([0xb4, 0, 0xb0]);
        frames(&mut b, 12);
    }
    let out = check(&vgm(&[(0x84, 1789772)], &b));
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!(out.plain.contains("%1@4"), "50% pulse");
}

#[test]
fn sn76489_and_noise() {
    let mut b = vec![];
    for f in SCALE {
        let n = (3579545.0 / (32.0 * f)).round() as u32;
        b.extend([0x50, 0x80 | (n & 15) as u8, 0x50, (n >> 4) as u8 & 0x3f, 0x50, 0x90]);
        frames(&mut b, 12);
        b.extend([0x50, 0x9f]);
        frames(&mut b, 12);
    }
    b.extend([0x50, 0xe4, 0x50, 0xf0]);
    frames(&mut b, 24);
    let out = check(&vgm(&[(0x0c, 3579545)], &b));
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!(out.plain.contains("%2@1"), "white noise");
}

#[test]
fn game_boy_wave_channel() {
    let mut b = vec![0xb3, 0x16, 0x80, 0xb3, 0x14, 0x77, 0xb3, 0x15, 0xff];
    for k in 0..16u8 { b.extend([0xb3, 0x20 + k, (k << 4) | (15 - k)]) }
    let x = (2048.0 - 65536.0 / 220.0f64).round() as u32;
    b.extend([0xb3, 0x0a, 0x80, 0xb3, 0x0c, 0x20, 0xb3, 0x0d, x as u8, 0xb3, 0x0e, 0x80 | (x >> 8) as u8]);
    frames(&mut b, 30);
    let out = check(&vgm(&[(0x80, 4194304)], &b));
    assert!(out.plain.contains("#WAV0{"), "the wave RAM becomes a wavetable");
    assert_eq!(notes(&out.plain, 0), ["4a"]);
}

#[test]
fn ym2151_voice() {
    let mut b = vec![0x54, 0x20, 0xc7];
    for s in 0..4u8 {
        for (reg, v) in [(0x40, 1), (0x60, if s == 0 { 0x10 } else { 0x7f }), (0x80, 0x1f), (0xa0, 0), (0xc0, 0), (0xe0, 0x0f)] { b.extend([0x54, reg + s * 8, v]) }
    }
    for semis in [-9i32, -5, -2, 0, 3] {
        let rel = 69 + semis - 61;
        let code = [0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14][rel.rem_euclid(12) as usize];
        b.extend([0x54, 0x28, ((4 + rel.div_euclid(12)) << 4) as u8 | code, 0x54, 0x08, 0x78]);
        frames(&mut b, 12);
        b.extend([0x54, 0x08, 0]);
        frames(&mut b, 12);
    }
    let out = check(&vgm(&[(0x30, 3579545)], &b));
    assert!(out.plain.contains("#OPM@0{7,0,"), "an FM voice from the patch registers");
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
}

/// A 4-channel ProTracker module: sample 1 is a looped 32-frame square wave; one pattern plays
/// C-2 E-2 G-2 C-3, then silences it.
fn protracker() -> Vec<u8> {
    let mut d = vec![0u8; 1084];
    d[..4].copy_from_slice(b"test");
    let s = 20;
    d[s + 22..s + 24].copy_from_slice(&16u16.to_be_bytes()); // 32 bytes
    d[s + 25] = 64;
    d[s + 28..s + 30].copy_from_slice(&16u16.to_be_bytes()); // loop all of it
    d[950] = 1;
    d[1080..1084].copy_from_slice(b"M.K.");
    let mut pat = vec![0u8; 64 * 4 * 4];
    for (row, period) in [(0, 428u16), (8, 339), (16, 285), (24, 214)] {
        let c = &mut pat[row * 16..row * 16 + 4];
        c[0] = (period >> 8) as u8;
        c[1] = period as u8;
        c[2] = 0x10; // sample 1
    }
    pat[32 * 16 + 2..32 * 16 + 4].copy_from_slice(&[0x0c, 0x00]); // C00: silence
    d.extend(pat);
    d.extend((0..32).map(|i| if i < 16 { 100u8 } else { 156 }));
    d
}

#[test]
fn mod_square_wave() {
    let opt = Options { wavetables: true, ..Options::default() };
    let out = convert(&protracker(), &opt).unwrap();
    assert_eq!(render(&out.plain, 60), render(&out.mml, 60), "written MML must sound like the plain conversion");
    // A 32-frame cycle played at 3546895 / 428 Hz is 259 Hz: just under middle C.
    assert!(out.plain.contains("#WAV0{"), "the looped sample becomes a wavetable");
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "6c"]);
}

#[test]
fn mod_sample_plays_as_pcm() {
    let out = check_with(&protracker(), &Options { exact: true, ..Options::default() });
    assert!(out.plain.contains("#PCMB0{") && out.plain.contains("%7@0"), "the sample is embedded and played with %7");
    let track = out.plain.split(";\n").find(|t| t.contains("%7")).unwrap();
    assert!(track.contains("o5c2o5e2o5g2o6c2&v0o6c92r"), "C-2 E-2 G-2 C-3, then off a tick after C00: {track}");
    let want = sion_converter::reference(&protracker()).unwrap();
    let db = sion_converter::snr(&want, &sion_converter::render_raw(&out.mml, 60.0));
    assert!(db > 50.0, "conversion differs from the tracker mix: {db:.1} dB");
}

#[test]
fn mod_written_as_by_hand() {
    // By default a module is laid out by its patterns: a comment per track, a single-cycle loop as a wavetable,
    // and the notes as written (C-2 E-2 G-2 C-3, half notes, then silence from the C00).
    let out = check(&protracker());
    println!("{}\n{}", out.mml, out.plain);
    assert!(out.mml.contains("// Track 1, channel 1") && out.mml.contains("#WAV0{"), "{}", out.mml);
    assert!(out.mml.contains("o5c e g <c"), "{}", out.mml);
}

/// A format 0 MIDI file at 96 ticks per quarter: (delta ticks, event bytes).
fn smf(events: &[(u32, &[u8])]) -> Vec<u8> {
    let mut trk = vec![];
    for &(dt, ev) in events.iter().chain(&[(0, &[0xff, 0x2f, 0][..])]) {
        let mut v = vec![(dt & 0x7f) as u8];
        let mut d = dt >> 7;
        while d > 0 { v.insert(0, (d & 0x7f) as u8 | 0x80); d >>= 7 }
        trk.extend(v);
        trk.extend_from_slice(ev);
    }
    let mut f = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    f.extend((trk.len() as u32).to_be_bytes());
    f.extend(trk);
    f
}

#[test]
fn midi_written_by_bars() {
    // 3/4: a bar of three quarter notes, then a note held for two bars; a swept kick (pitch table) and a snare
    // (keyed off at once) each held across bar lines until the next hit.
    let q = 96;
    let out = check(&smf(&[
        (0, &[0xff, 0x58, 4, 3, 2, 24, 8]),
        (0, &[0x90, 60, 100]), (0, &[0x99, 36, 100]), (q, &[0x80, 60, 0]),
        (0, &[0x90, 62, 100]), (0, &[0x99, 38, 100]), (q, &[0x80, 62, 0]),
        (0, &[0x90, 64, 100]), (q, &[0x80, 64, 0]),
        (0, &[0x90, 65, 100]), (6 * q, &[0x80, 65, 0]),
        (0, &[0x99, 36, 100]), (0, &[0x99, 38, 100]), (q, &[0x89, 36, 0]),
    ]));
    println!("{}\n{}", out.mml, out.plain);
    // One line per 3/4 bar: the held note slurred across the bar lines.
    assert!(out.mml.contains("// Track 1, channel 1\n") && out.mml.contains("// Track 2, drums: kick"), "{}", out.mml);
    assert!(out.mml.contains("\no5c d e\no5f2.&\no5f2.;"), "{}", out.mml);
    // The drum hits aren't cut at the bar lines: their lines run on to the next hit.
    assert!(out.mml.contains("np0\no3a-1^1^4\no3a-;") && out.mml.contains("\nr o6c1^1\no6c;"), "{}", out.mml);
}

/// Signal-to-difference (dB) of SiON's left channel against `want` (mono, in VGM time), up to overall level.
/// The MML's timeline is offset from the VGM's (it starts at the converter's frame phase, after a lead-in that
/// lines up its rows): align the first sound, then try a few frames either way.
fn match_db(mml: &str, want: &[f64]) -> f64 {
    // (Against the chips' own output: without the Mega Drive's master shelf, which matches a player's.)
    let mml = &mml.replace("#EFFECT0{hb9000,1,-3};", "");
    let got: Vec<f32> = sion_converter::render_raw(mml, 60.0).iter().step_by(2).copied().collect();
    let want: Vec<f32> = want.iter().map(|v| *v as f32).collect();
    let first = |x: &[f32]| x.iter().position(|v| v.abs() > 1e-6).unwrap_or(0) as i64;
    let lag = first(&got) - first(&want);
    (lag - 4..=lag + 4).map(|l| {
        let (w, g) = if l >= 0 { (&want[..], &got[(l as usize).min(got.len())..]) } else { (&want[((-l) as usize).min(want.len())..], &got[..]) };
        sion_converter::snr(w, g)
    }).fold(f64::NEG_INFINITY, f64::max)
}

/// Add a sample's sound to `out`: `frames` played from VGM time `at` at `rate` frames per second, linearly
/// interpolated (at 44100 this is the frames themselves, held: a DAC's output).
fn mix(out: &mut Vec<f64>, at: f64, rate: f64, frames: &[f64]) {
    let n = (frames.len() as f64 * 44100.0 / rate).ceil() as usize + 2;
    if out.len() < at as usize + n + 1 { out.resize(at as usize + n + 1, 0.0) }
    for i in (at.ceil() as usize)..(at as usize + n) {
        let p = (i as f64 - at) * rate / 44100.0;
        let (k, f) = (p as usize, p.fract());
        let v = |k: usize| frames.get(k).copied().unwrap_or(0.0);
        out[i] += v(k) + (v(k + 1) - v(k)) * f;
    }
}

fn block(ty: u8, body: &[u8]) -> Vec<u8> { let mut b = vec![0x67, 0x66, ty]; b.extend((body.len() as u32).to_le_bytes()); b.extend(body); b }

fn wait(b: &mut Vec<u8>, n: u16) { b.extend([0x61, n as u8, (n >> 8) as u8]) }

const EXACT: Options = Options { grid: None, gain: None, wavetables: false, exact: false, exact_pcm: true, exact_rate: false, track: None };

/// Convert both ways: (default, `--exact-pcm`).
fn both(data: &[u8]) -> (sion_converter::Converted, sion_converter::Converted) { (check(data), check_with(data, &EXACT)) }

#[test]
fn ym2612_dac_samples() {
    // A 300-byte drum in the data bank, played twice from it (0x8n: write, then wait 2), then 100 of its bytes
    // written directly every 3 frames.
    let drum: Vec<u8> = (0..300).map(|i| if i == 299 { 128 } else { (128.0 + 100.0 * (i as f64 * 0.3).sin() * (-(i as f64) / 120.0).exp()) as u8 }).collect();
    let f = |v: u8| (v as f64 - 128.0) / 128.0;
    let mut b = block(0, &drum);
    b.extend([0x52, 0x2b, 0x80]);
    let (mut held, mut played, mut t) = (vec![], vec![], 0u64);
    for _ in 0..2 {
        wait(&mut b, 5000);
        t += 5000;
        b.extend([0xe0, 0, 0, 0, 0]);
        b.extend(std::iter::repeat_n(0x82, drum.len()));
        // The DAC holds each byte for its 2 frames; stored once, the drum plays its bytes at 22050 Hz.
        mix(&mut held, t as f64, 44100.0, &drum.iter().flat_map(|&v| [f(v); 2]).collect::<Vec<_>>());
        mix(&mut played, t as f64, 22050.0, &drum.iter().map(|&v| f(v)).collect::<Vec<_>>());
        t += 600;
    }
    wait(&mut b, 7000);
    t += 7000;
    for &v in &drum[..100] { b.extend([0x52, 0x2a, v]); wait(&mut b, 3) }
    b.extend([0x52, 0x2a, 128]);
    mix(&mut held, t as f64, 44100.0, &drum[..100].iter().flat_map(|&v| [f(v); 3]).collect::<Vec<_>>());
    mix(&mut played, t as f64, 14700.0, &drum[..100].iter().map(|&v| f(v)).collect::<Vec<_>>());
    wait(&mut b, 4000);
    let (out, exact) = both(&vgm(&[(0x2c, 7670453)], &b));
    assert_eq!(out.plain.matches("#PCMB").count(), 2, "the bank's drum (stored once) and the directly written bytes");
    assert!(out.plain.contains("}22050,60,"), "the drum at the rate the driver plays it");
    assert_eq!(out.plain.matches("o5c").count(), 3, "three sample notes");
    let (db, xdb) = (match_db(&out.mml, &played), match_db(&exact.mml, &held));
    println!("{db:.1} dB, exact {xdb:.1} dB");
    assert!(db > 50.0, "each byte once, at the driver's rate: {db:.1} dB");
    assert!(xdb > 60.0, "--exact-pcm: the DAC output as written: {xdb:.1} dB");
}

#[test]
fn ym2612_dac_stream() {
    // The same drum through the DAC stream commands at 22050 Hz (a byte every 2 frames), twice: by start offset
    // (0x93) and by block (0x95); the second stops early (0x94).
    let drum: Vec<u8> = (0..300).map(|i| if i == 299 { 128 } else { (128.0 + 90.0 * (i as f64 * 0.25).sin()) as u8 }).collect();
    let f = |v: u8| (v as f64 - 128.0) / 128.0;
    let mut b = block(0, &drum);
    b.extend([0x52, 0x2b, 0x80]);
    b.extend([0x90, 0, 0x02, 0, 0x2a, 0x91, 0, 0x00, 1, 0, 0x92, 0]);
    b.extend(22050u32.to_le_bytes());
    let (mut held, mut played) = (vec![], vec![]);
    let frames: Vec<f64> = drum.iter().flat_map(|&v| [f(v); 2]).collect();
    let bytes: Vec<f64> = drum.iter().map(|&v| f(v)).collect();
    wait(&mut b, 3000);
    b.extend([0x93, 0, 0, 0, 0, 0, 0x01]);
    b.extend((drum.len() as u32).to_le_bytes());
    mix(&mut held, 3000.0, 44100.0, &frames);
    mix(&mut played, 3000.0, 22050.0, &bytes);
    wait(&mut b, 6000);
    b.extend([0x95, 0, 0, 0, 0]);
    wait(&mut b, 200);
    b.extend([0x94, 0]);
    // (Stopped mid-sample, the DAC holds its last value: exactly, it is kept for one frame, then the DC offset
    // that follows is left out; stored once, the note ends a byte after the last one written.)
    mix(&mut held, 9000.0, 44100.0, &frames[..199]);
    mix(&mut played, 9000.0, 22050.0, &bytes[..100]);
    wait(&mut b, 3000);
    let (out, exact) = both(&vgm(&[(0x2c, 7670453)], &b));
    assert_eq!(out.plain.matches("o5c").count(), 2, "two streamed hits");
    assert!(out.plain.split("@ph").skip(1).any(|p| p.split('o').next().unwrap().contains(',')), "the second plays just its frames (`@ph start,length`)");
    assert_eq!(out.plain.matches("#PCMB").count(), 1, "one sample: the bank");
    let (db, xdb) = (match_db(&out.mml, &played), match_db(&exact.mml, &held));
    println!("{db:.1} dB, exact {xdb:.1} dB");
    assert!(db > 45.0, "the streamed bytes, once each (the cut one stopping on its frame): {db:.1} dB");
    assert!(xdb > 50.0, "--exact-pcm: the streamed DAC output as written: {xdb:.1} dB");
}

/// Set `level` (the DMC's output, which holds between samples) to `frames` played from VGM time `at` at `rate`
/// frames per second, linearly interpolated, holding the level up to there.
fn play_level(level: &mut Vec<f64>, at: f64, rate: f64, frames: &[f64]) {
    let n = (frames.len() as f64 * 44100.0 / rate).ceil() as usize + 2;
    let last = level.last().copied().unwrap_or(0.0);
    level.resize(at as usize + n + 1, last);
    for i in (at.ceil() as usize)..=(at as usize + n) {
        let p = (i as f64 - at) * rate / 44100.0;
        let (k, f) = (p as usize, p.fract());
        let v = |k: usize| frames.get(k).or(frames.last()).copied().unwrap_or(0.0);
        level[i] = v(k) + (v(k + 1) - v(k)) * f;
    }
}

/// The DC blocker a DPCM channel's level goes through (first order, 60 Hz).
fn dc_block(x: &[f64]) -> Vec<f64> {
    let a = 1.0 / (1.0 + std::f64::consts::TAU * 60.0 / 44100.0);
    let (mut y, mut prev) = (0.0, 0.0);
    x.iter().map(|&v| { y = a * (y + v - prev); prev = v; y }).collect()
}

#[test]
fn nes_noise_mode_change_mid_note() {
    // Long-mode noise hits every 6 frames from the fifth row; the last switches to short mode two frames in, without a new key-on:
    // one slurred note that swaps to `@10` there. A DPCM sample in the song makes the score count in SiON ticks
    // (`sub` per frame), where the swap must land too, not at the note's start.
    let mut b = block(0xc2, &[0x00, 0xc0, 0x55, 0xaa]);
    b.extend([0xb4, 0x10, 0x0f, 0xb4, 0x12, 0x00, 0xb4, 0x13, 0x00, 0xb4, 0x0c, 0x3f, 0xb4, 0x0e, 0x05]);
    for i in 0..8 {
        // (Pulse notes every row, so the score finds the rows.)
        b.extend([0xb4, 0x15, if i == 0 { 0x11 } else if i < 4 { 0x01 } else { 0x09 }, 0xb4, 0x00, 0xbf, 0xb4, 0x02, 0x80 + i * 8, 0xb4, 0x03, 0x01]);
        if i >= 4 { b.extend([0xb4, 0x0f, 0x08]) }
        if i == 7 { wait(&mut b, 735 * 2); b.extend([0xb4, 0x0e, 0x85]); wait(&mut b, 735 * 4) } else { wait(&mut b, 735 * 6) }
    }
    b.extend([0xb4, 0x15, 0x00]);
    wait(&mut b, 735 * 6);
    let out = check(&vgm(&[(0x84, 1789773)], &b));
    assert!(out.plain.contains("%7"), "the DPCM sample: {}", out.plain);
    let noise = out.plain.lines().find(|l| l.contains("%1@9")).unwrap_or_else(|| panic!("long noise: {}", out.plain));
    let (long, short) = (noise.rfind("%1@9").unwrap(), noise.find("@10").unwrap_or_else(|| panic!("short noise: {noise}")));
    assert!(short > long && noise[long..short].contains('&'), "short mode only after the slur: {noise}");
}

#[test]
fn nes_dpcm_and_raw_pcm() {
    // A 17-byte DPCM sample at $C000 played twice at the top rate, then levels written to $4011 every 3 frames.
    // The DMC's level (64, from $4011) holds between the samples; the channel playing them takes its DC out.
    let bits: Vec<u8> = (0..17u8).map(|i| [0x0f, 0xf0, 0x33, 0xcc, 0xaa, 0x55, 0x3c][i as usize % 7]).collect();
    let mut body = vec![0x00, 0xc0];
    body.extend(&bits);
    let mut b = block(0xc2, &body);
    b.extend([0xb4, 0x15, 0x00, 0xb4, 0x11, 64, 0xb4, 0x10, 0x0f, 0xb4, 0x12, 0x00, 0xb4, 0x13, 0x01]);
    let rate = 1789773.0 / 54.0;
    let (mut held, mut played, mut dmc, mut t) = (vec![], vec![], vec![], 0u64);
    for _ in 0..2 {
        wait(&mut b, 3000);
        t += 3000;
        b.extend([0xb4, 0x15, 0x10]);
        let (mut l, mut frames) = (64i32, vec![64.0]);
        for byte in &bits { for k in 0..8 { if byte >> k & 1 != 0 { if l <= 125 { l += 2 } } else if l >= 2 { l -= 2 } frames.push(l as f64) } }
        play_level(&mut dmc, t as f64, rate, &frames);
        assert_eq!(l, 64);
        wait(&mut b, 2000);
        t += 2000;
        b.extend([0xb4, 0x15, 0x00]);
    }
    wait(&mut b, 3000);
    t += 3000;
    let levels: Vec<f64> = (0..200).map(|k| ((k as f64 * 0.2).sin() * 40.0).trunc()).collect();
    for &v in &levels { b.extend([0xb4, 0x11, (64 + v as i32) as u8]); wait(&mut b, 3) }
    b.extend([0xb4, 0x11, 64]);
    mix(&mut held, t as f64, 44100.0, &levels.iter().flat_map(|&v| [v; 3]).collect::<Vec<_>>());
    mix(&mut played, t as f64, 14700.0, &levels);
    wait(&mut b, 4000);
    dmc.resize(held.len().max(played.len()) + 4000, 64.0);
    for (i, v) in dc_block(&dmc).into_iter().enumerate() {
        for out in [&mut held, &mut played] { if out.len() <= i { out.resize(i + 1, 0.0) } out[i] += v }
    }
    let (out, exact) = both(&vgm(&[(0x84, 1789773)], &b));
    assert!(out.plain.matches("#PCMB").count() >= 2, "the DPCM sample and the written levels");
    let (db, xdb) = (match_db(&out.mml, &played), match_db(&exact.mml, &held));
    println!("{db:.1} dB, exact {xdb:.1} dB");
    assert!(db > 50.0, "DPCM and $4011 levels, once each: {db:.1} dB");
    assert!(xdb > 50.0, "--exact-pcm: DPCM and $4011 levels as output: {xdb:.1} dB");
}

#[test]
fn ym2610_adpcm() {
    // ADPCM-A: one 256-byte unit of nibbles 0 (each adds the smallest step: a ramp); ADPCM-B: the same bytes at
    // half rate (delta-N 0x8000), so an octave below its root.
    let rom = vec![0u8; 256];
    let mut rb = (rom.len() as u32).to_le_bytes().to_vec();
    rb.extend(0u32.to_le_bytes());
    rb.extend(&rom);
    let mut b = block(0x82, &rb);
    b.extend(block(0x83, &rb));
    for (reg, v) in [(0x01, 0x3f), (0x08, 0xdf), (0x10, 0), (0x18, 0), (0x20, 0), (0x28, 0)] { b.extend([0x59, reg, v]) }
    wait(&mut b, 2000);
    b.extend([0x59, 0x00, 0x01]);
    wait(&mut b, 6000);
    for (reg, v) in [(0x11, 0xc0), (0x12, 0), (0x13, 0), (0x14, 0), (0x15, 0), (0x19, 0x00), (0x1a, 0x80), (0x1b, 0xff), (0x10, 0x80)] { b.extend([0x58, reg, v]) }
    wait(&mut b, 8000);
    let (out, exact) = both(&vgm(&[(0x4c, 8000000)], &b));
    assert_eq!(out.plain.matches("#PCMB").count(), 2, "an ADPCM-A and an ADPCM-B sample");
    // A: the accumulator steps by 2 per nibble (step 16, (2*0+1)*16/8); B: by 15 ((2*0+1)*127/8), the step
    // staying at its minimum.
    let a: Vec<f64> = (1..=512).map(|k| (2 * k) as f64 / 2048.0 * 15.0 / 4.0).collect();
    let bb: Vec<f64> = (1..=512).map(|k| (15 * k) as f64 / 32768.0 * 255.0 / 64.0).collect();
    let mut want = vec![];
    mix(&mut want, 2000.0, 8000000.0 / 432.0, &a);
    mix(&mut want, 8000.0, 8000000.0 / 144.0 / 2.0, &bb);
    let (db, xdb) = (match_db(&out.mml, &want), match_db(&exact.mml, &want));
    println!("{db:.1} dB, exact {xdb:.1} dB");
    assert!(db > 40.0, "ADPCM in 8 bits, as the chip plays it: {db:.1} dB");
    assert!(xdb > 60.0, "--exact-pcm: ADPCM in 16 bits: {xdb:.1} dB");
    assert!(out.plain.contains("o4c"), "ADPCM-B at half rate plays an octave down");
}

#[test]
fn mega_drive_mix() {
    // The same YM2612 patch (algorithm 7, S1 alone at full level, feedback 3) on channel 1 (centre) and channel 2
    // (left only), and a PSG square at full volume.
    let mut b = vec![0x52, 0x22, 0, 0x52, 0x27, 0, 0x52, 0x2b, 0];
    for ch in 0..2u8 {
        for slot in [0u8, 4, 8, 12] {
            let r = slot + ch;
            b.extend([0x52, 0x30 + r, 1, 0x52, 0x40 + r, if slot == 0 { 0 } else { 127 }, 0x52, 0x50 + r, 31, 0x52, 0x60 + r, 0, 0x52, 0x70 + r, 0, 0x52, 0x80 + r, 15]);
        }
        b.extend([0x52, 0xb0 + ch, 7 | 3 << 3, 0x52, 0xb4 + ch, if ch == 0 { 0xc0 } else { 0x80 }, 0x52, 0xa4 + ch, 0x22, 0x52, 0xa0 + ch, 0x69, 0x52, 0x28, 0xf0 | ch]);
    }
    b.extend([0x50, 0x8e, 0x50, 0x07, 0x50, 0x90]);
    frames(&mut b, 30);
    let out = check(&vgm(&[(0x0c, 3579545), (0x2c, 7670453)], &b));
    // The chips feed back the sum of S1's last two outputs: SiON's level one higher, its loop the chips' way.
    assert!(out.plain.contains("#FBMODE{chip};"), "chip-style feedback");
    assert!(out.plain.contains("#OPN@0{7,4,"), "feedback 3 is SiON's 4");
    let tracks: Vec<&str> = out.plain.split(";\n").filter(|t| !t.starts_with('#')).collect();
    let track = |f: &dyn Fn(&str) -> bool| *tracks.iter().find(|t| f(t)).unwrap();
    // In 0.75 dB steps: the centred FM note at full volume (v128), the one on one side 3 dB down (the chip
    // switches each side on or off; SiON pans at constant power), and the PSG 12 dB under the FM.
    assert!(!track(&|t| t.contains("%6") && !t.contains("@p")).contains('v'), "centred FM at v128");
    assert!(track(&|t| t.contains("@p-64")).contains("v124"), "left-only FM at v124");
    assert!(track(&|t| t.contains("%1@4")).contains("v112"), "PSG at v112");
}

#[test]
fn fast_noise_level() {
    // SN76489 white noise shifting with tone 3 at its fastest (112 kHz) keeps about 37% of its power below
    // 22 kHz, at the slowest rate (clock / 2048) nearly all.
    let mut b = vec![0x50, 0xc1, 0x50, 0x00, 0x50, 0xe7, 0x50, 0xf0];
    frames(&mut b, 30);
    b.extend([0x50, 0xe6, 0x50, 0xf0]);
    frames(&mut b, 30);
    let out = check(&vgm(&[(0x0c, 3579545)], &b));
    let t = out.plain.split(";\n").find(|t| t.contains("%2@1")).unwrap();
    // (Volumes in 0.75 dB steps: the fast noise 4.3 dB down, at v122; the slow one at full, v128.)
    let (fast, slow) = (t.find("v122").expect("fast noise at v122"), t.find("v128").expect("slow noise at v128"));
    assert!(fast < slow, "the fast noise first: {t}");
}

#[test]
fn vgm_loop_point() {
    // SN76489: channel 0 plays C in the intro, then G and A in the loop; channel 1 holds E through the loop point
    // and plays C louder at the end, so the loop has to set its volume back when it goes round.
    let tone = |b: &mut Vec<u8>, c: u8, f: f64, att: u8| {
        let n = (3579545.0 / (32.0 * f)).round() as u32;
        b.extend([0x50, 0x80 | c << 5 | (n & 15) as u8, 0x50, (n >> 4) as u8 & 0x3f, 0x50, 0x90 | c << 5 | att]);
    };
    let mut b = vec![];
    tone(&mut b, 0, SCALE[0], 0);
    frames(&mut b, 6);
    // (Channel 0 off before the loop: a pitch change without a key-on would carry its note on, slurred.)
    b.extend([0x50, 0x9f]);
    tone(&mut b, 1, SCALE[1], 6);
    frames(&mut b, 6);
    let lp = 0x100 + b.len();
    tone(&mut b, 0, SCALE[2], 2);
    frames(&mut b, 6);
    b.extend([0x50, 0xbf]);
    frames(&mut b, 6);
    tone(&mut b, 0, SCALE[3], 4);
    tone(&mut b, 1, SCALE[4], 0);
    frames(&mut b, 12);
    let mut data = vgm(&[(0x0c, 3579545), (0x18, 36 * 735), (0x1c, (lp - 0x1c) as u32), (0x20, 24 * 735)], &b);
    let out = convert(&data, &Options::default()).unwrap();
    assert!((out.loop_secs.unwrap() - 0.4).abs() < 1e-6 && (out.secs - 0.6).abs() < 1e-6, "{} {:?}", out.secs, out.loop_secs);
    let (plain, mml) = (render(&out.plain, 2), render(&out.mml, 2));
    assert_eq!(plain, mml, "written MML must sound like the plain conversion, across the loop too");
    assert!(plain.len() >= sion::RATE as usize * 2 * 2, "a looping song plays on");
    // The second time round sounds like the first, volumes included. (Except for the held E: the first time it
    // carries on slurred from before the loop point, the second time it starts afresh, so its waveform's phase
    // differs until it ends at 0.3 s.) In samples: the loop starts 0.2 s in and lasts 0.4 s.
    let (lp, len, held) = (sion::RATE as usize / 5 * 2, sion::RATE as usize * 2 / 5 * 2, sion::RATE as usize / 8 * 2);
    assert!(mml[lp + held..lp + len] == mml[lp + len + held..lp + 2 * len], "second pass differs");
    // Without the loop point it plays once.
    data[0x1c..0x24].fill(0);
    assert!(convert(&data, &Options::default()).unwrap().loop_secs.is_none());
}

#[test]
fn vgm_driver_off_its_header_rate() {
    // A driver run off a timer at 62.7 Hz (703 samples a frame) though the header says 60 Hz, as Lightening
    // Force's: each frame starts with a burst of writes, and every 6th frame keys a note on partway through it,
    // 0.2 or 0.55 of a frame in by turns. The notes must come out evenly spaced: a 60 Hz grid, or frames split at
    // the wrong point, drags every other note into a neighbouring frame (16 ms off).
    const P: u16 = 703;
    let mut b = vec![];
    let n = (3579545.0 / (32.0 * SCALE[0])).round() as u32;
    for k in 0..96 {
        b.extend([0x50, 0xff]);
        if k % 6 == 0 {
            let late = if k % 12 == 0 { P / 5 } else { P * 11 / 20 };
            wait(&mut b, late);
            b.extend([0x50, 0x80 | (n & 15) as u8, 0x50, (n >> 4) as u8 & 0x3f, 0x50, 0x90]);
            wait(&mut b, P - late);
        } else {
            if k % 6 == 2 { b.extend([0x50, 0x9f]) }
            wait(&mut b, P);
        }
    }
    let mut data = vgm(&[(0x0c, 3579545)], &b);
    data[0x24..0x28].copy_from_slice(&60u32.to_le_bytes());
    let out = check(&data);
    let audio = render(&out.mml, 2);
    // Where each note starts: the first sound after 1000 samples of silence.
    let loud = |i: usize| audio[i * 2].abs() > 0.01;
    let starts: Vec<usize> = (0..audio.len() / 2).filter(|&i| loud(i) && (i.saturating_sub(1000)..i).all(|j| !loud(j))).collect();
    assert_eq!(starts.len(), 16, "{starts:?}");
    // The log's notes are 0.35 of a frame from evenly spaced; a note in the wrong frame is 0.65 off.
    for w in starts.windows(2) { assert!((w[1] - w[0]).abs_diff(6 * P as usize) <= (0.4 * P as f64) as usize, "{starts:?}") }
}

// ---------------------------------------------------------------------------------------------------------
// NSF / NSFE: small sound drivers, hand-assembled, that the converter runs on its 6502.

/// An NSF header for a program loaded at $8000 with INIT at $8000 and PLAY at $8010 (60 Hz NTSC).
fn nsf(songs: u8, banks: [u8; 8], chips: u8, prog: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 0x80];
    h[..5].copy_from_slice(b"NESM\x1a");
    (h[5], h[6], h[7]) = (1, songs, 1);
    for (o, v) in [(8, 0x8000u16), (0x0a, 0x8000), (0x0c, 0x8010), (0x6e, 16639)] { h[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
    h[0x0e..0x13].copy_from_slice(b"Scale");
    h[0x70..0x78].copy_from_slice(&banks);
    h[0x7b] = chips;
    h.extend_from_slice(prog);
    h
}

/// Place `code` at `addr` in a program image starting at $8000.
fn put(prog: &mut Vec<u8>, addr: usize, code: &[u8]) {
    let at = addr - 0x8000;
    if prog.len() < at + code.len() { prog.resize(at + code.len(), 0) }
    prog[at..at + code.len()].copy_from_slice(code);
}

/// Pulse 1 periods of the C major test scale (low bytes, high bytes with the longest length).
fn scale_periods() -> ([u8; 5], [u8; 5]) {
    let t: Vec<u32> = SCALE.iter().map(|f| (1789773.0 / (16.0 * f)).round() as u32 - 1).collect();
    (std::array::from_fn(|k| t[k] as u8), std::array::from_fn(|k| (t[k] >> 8) as u8 | 0xf8))
}

/// One frame of a driver that plays the scale on pulse 1 (a note every 12 frames, from the tables at $9040 and
/// $9048), its frame counter in $00 and note in $01.
const SCALE_TICK: &[u8] = &[
    0xa5, 0x00, 0xd0, 0x1c, // LDA $00; BNE skip
    0xa6, 0x01, 0xa9, 0xbf, 0x8d, 0x00, 0x40, // LDX $01; LDA #$BF; STA $4000
    0xbd, 0x40, 0x90, 0x8d, 0x02, 0x40, // LDA $9040,X; STA $4002
    0xbd, 0x48, 0x90, 0x8d, 0x03, 0x40, // LDA $9048,X; STA $4003
    0xe8, 0xe0, 0x05, 0xd0, 0x02, 0xa2, 0x00, // INX; CPX #5; BNE ok; LDX #0
    0x86, 0x01, // ok: STX $01
    0xe6, 0x00, 0xa5, 0x00, 0xc9, 0x0c, 0xd0, 0x04, 0xa9, 0x00, 0x85, 0x00, // skip: INC $00; LDA $00; CMP #12; BNE done; LDA #0; STA $00
    0x60, // done: RTS
];

/// A driver that plays the scale on pulse 1, a note every 12 frames, and starts over after the fifth: its
/// state (frame counter $00, note $01) comes round after 60 frames, so the song loops.
/// Bankswitched: the code is in bank 0 at $8000, the note tables in bank 2 at $9000 (bank 1 is filler), and a
/// 17-byte DPCM sample, played by INIT, in bank 3 at $C000.
fn looping_scale() -> Vec<u8> {
    let mut p = vec![];
    put(&mut p, 0x8000, &[
        0xa9, 0x0f, 0x8d, 0x15, 0x40, // LDA #$0F; STA $4015
        0xa9, 0x00, 0x85, 0x00, 0x85, 0x01, // LDA #0; STA $00; STA $01
        0x4c, 0x00, 0x81, // JMP $8100 (DPCM)
    ]);
    put(&mut p, 0x8010, SCALE_TICK);
    // DPCM: $C000, 17 bytes, the top rate, from level 64.
    put(&mut p, 0x8100, &[0xa9, 64, 0x8d, 0x11, 0x40, 0xa9, 0x00, 0x8d, 0x12, 0x40, 0xa9, 0x01, 0x8d, 0x13, 0x40, 0xa9, 0x0f, 0x8d, 0x10, 0x40, 0xa9, 0x1f, 0x8d, 0x15, 0x40, 0x60]);
    p.resize(0x1000, 0);
    p.extend(std::iter::repeat_n(0xff, 0x1000));
    let (lo, hi) = scale_periods();
    let mut tables = vec![0u8; 0x1000];
    tables[0x40..0x45].copy_from_slice(&lo);
    tables[0x48..0x4d].copy_from_slice(&hi);
    p.extend(tables);
    let mut dpcm: Vec<u8> = (0..17u8).map(|i| [0x0f, 0xf0, 0x33, 0xcc, 0xaa, 0x55, 0x3c][i as usize % 7]).collect();
    dpcm.resize(0x1000, 0);
    p.extend(dpcm);
    nsf(1, [0, 2, 0, 0, 3, 0, 0, 0], 0, &p)
}

#[test]
fn nsf_loops_where_its_state_repeats() {
    let out = check(&looping_scale());
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!(out.plain.contains("%1@4"), "50% pulse");
    assert!(out.plain.contains("#PCMB") && out.plain.contains("%7"), "the DPCM sample, from its bank");
    let lp = out.loop_secs.expect("a loop");
    assert!((lp - 60.0 * 16639e-6).abs() < 0.01, "the loop is the 60 frames: {lp}");
    let (plain, mml) = (render(&out.plain, 3), render(&out.mml, 3));
    assert_eq!(plain, mml, "written MML must sound like the plain conversion, across the loop too");
}

#[test]
fn nsf_song_that_ends() {
    // Three notes 12 frames apart, then the driver silences the APU every frame but keeps counting frames in
    // $02-$03 (so its state never repeats): the song ends after its last note instead of looping silence.
    let mut p = vec![];
    put(&mut p, 0x8000, &[0xa9, 0x0f, 0x8d, 0x15, 0x40, 0x60]); // LDA #$0F; STA $4015; RTS
    put(&mut p, 0x8010, &[
        0xe6, 0x02, 0xd0, 0x02, 0xe6, 0x03, // INC $02; BNE +2; INC $03
        0xa5, 0x04, 0xd0, 0x1e, // LDA $04 (timer); BNE dec
        0xa5, 0x00, 0xc9, 0x03, 0xb0, 0x1b, // LDA $00 (notes played); CMP #3; BCS end
        0xa9, 0xbf, 0x8d, 0x00, 0x40, // LDA #$BF; STA $4000
        0xa6, 0x00, 0xbd, 0x50, 0x80, 0x8d, 0x02, 0x40, // LDX $00; LDA $8050,X; STA $4002
        0xa9, 0xf8, 0x8d, 0x03, 0x40, // LDA #$F8; STA $4003
        0xe6, 0x00, 0xa9, 0x0c, 0x85, 0x04, // INC $00; LDA #12; STA $04
        0xc6, 0x04, 0x60, // dec: DEC $04; RTS
        0xa9, 0x00, 0x8d, 0x15, 0x40, 0x60, // end: LDA #0; STA $4015; RTS
    ]);
    let t: Vec<u8> = [523.25, 659.25, 783.99].iter().map(|f| ((1789773.0 / (16.0 * f)) as f64).round() as u8 - 1).collect();
    put(&mut p, 0x8050, &t);
    let out = check(&nsf(1, [0; 8], 0, &p));
    assert!(out.loop_secs.is_none(), "no loop of silence");
    assert_eq!(notes(&out.plain, 0), ["6c", "6e", "6g"]);
    assert!(out.secs < 1.0, "ends after its notes: {}", out.secs);
}

#[test]
fn nsf_vrc6() {
    // VRC6: pulse 1 at A (duty 4/16: SiON's 25% pulse), pulse 2 at C (3/16: a wavetable), the saw at A an
    // octave down; for 60 frames, then all off.
    let per = |hz: f64, div: f64| (1789773.0 / (div * hz)).round() as u32 - 1;
    let (a, c, s) = (per(440.0, 16.0), per(523.25, 16.0), per(220.0, 14.0));
    let mut p = vec![];
    put(&mut p, 0x8000, &[
        0xa9, 0x00, 0x8d, 0x03, 0x90, // $9003 = 0
        0xa9, 0x3f, 0x8d, 0x00, 0x90, 0xa9, a as u8, 0x8d, 0x01, 0x90, 0xa9, 0x80 | (a >> 8) as u8, 0x8d, 0x02, 0x90,
        0xa9, 0x2f, 0x8d, 0x00, 0xa0, 0xa9, c as u8, 0x8d, 0x01, 0xa0, 0xa9, 0x80 | (c >> 8) as u8, 0x8d, 0x02, 0xa0,
        0xa9, 0x2a, 0x8d, 0x00, 0xb0, 0xa9, s as u8, 0x8d, 0x01, 0xb0, 0xa9, 0x80 | (s >> 8) as u8, 0x8d, 0x02, 0xb0,
        0x60,
    ]);
    // PLAY (at $8080): count frames in $00; on the 60th switch all three off.
    put(&mut p, 0x8080, &[
        0xa5, 0x00, 0xc9, 0x3c, 0xf0, 0x13, // LDA $00; CMP #60; BEQ done
        0xe6, 0x00, 0xa5, 0x00, 0xc9, 0x3c, 0xd0, 0x0b, // INC $00; LDA $00; CMP #60; BNE done
        0xa9, 0x00, 0x8d, 0x02, 0x90, 0x8d, 0x02, 0xa0, 0x8d, 0x02, 0xb0, // LDA #0; STA $9002; STA $A002; STA $B002
        0x60, // done: RTS
    ]);
    let mut f = nsf(1, [0; 8], 1, &p);
    f[0x0c..0x0e].copy_from_slice(&0x8080u16.to_le_bytes());
    let out = check(&f);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    // Pulses other than 50% are wavetables balanced around zero (no DC offset to follow the volume steps).
    let wave = |hi: i32, h: usize, lo: i32| format!("{{{}}}", (0..16).map(|j| if j < h { hi } else { lo }.to_string()).collect::<Vec<_>>().join(","));
    assert!(out.plain.contains(&wave(126, 4, -42)), "4/16 duty");
    assert!(out.plain.contains(&wave(117, 3, -27)), "3/16 duty");
    assert!(!out.plain.contains("%1@"), "no SiON APU pulse (it swings from -full to +full)");
    let all: Vec<String> = (0..out.tracks).flat_map(|t| notes(&out.plain, t)).collect();
    for n in ["5a", "6c", "4a"] { assert!(all.contains(&n.to_string()), "{n} in {all:?}") }
    assert!(out.loop_secs.is_none() && out.secs < 1.5, "ends when switched off: {} {:?}", out.secs, out.loop_secs);
}

#[test]
fn nsf_vrc6_saw_rate_envelope() {
    // The saw at A, its rate (the level, and so the waveform table) changed every frame, as a volume envelope
    // does: one held note whose waveform changes (`@n` in a slur), not a new key-on (a phase reset) every frame.
    let s = (1789773.0 / (14.0 * 220.0f64)).round() as u32 - 1;
    let mut p = vec![];
    put(&mut p, 0x8000, &[
        0xa9, 0x00, 0x8d, 0x03, 0x90, // $9003 = 0
        0xa9, 0x2a, 0x8d, 0x00, 0xb0, 0xa9, s as u8, 0x8d, 0x01, 0xb0, 0xa9, 0x80 | (s >> 8) as u8, 0x8d, 0x02, 0xb0,
        0x60,
    ]);
    // PLAY: count frames in $00; rate = 16 + (frame & 15); on the 60th frame the saw goes off.
    put(&mut p, 0x8080, &[
        0xa5, 0x00, 0xc9, 0x3c, 0xf0, 0x16, // LDA $00; CMP #60; BEQ done
        0xe6, 0x00, 0xa5, 0x00, 0x29, 0x0f, 0x69, 0x10, 0x8d, 0x00, 0xb0, // INC $00; LDA $00; AND #15; ADC #16; STA $B000
        0xa5, 0x00, 0xc9, 0x3c, 0xd0, 0x05, // LDA $00; CMP #60; BNE done
        0xa9, 0x00, 0x8d, 0x02, 0xb0, // LDA #0; STA $B002
        0x60, // done: RTS
    ]);
    let mut f = nsf(1, [0; 8], 1, &p);
    f[0x0c..0x0e].copy_from_slice(&0x8080u16.to_le_bytes());
    let out = check(&f);
    let t = out.plain.split(";\n").find(|t| !t.starts_with('#')).unwrap();
    assert!(notes(&out.plain, 0).iter().all(|n| n == "4a"));
    // (Every piece but the last slurred into the next, and the module set once.)
    assert_eq!(t.matches("o4a").count(), t.matches('&').count() + 1, "one note: {t}");
    assert_eq!(t.matches('%').count(), 1, "waveform changes as `@n` in the slur: {t}");
}

#[test]
fn nsfe_chunks_and_tracks() {
    // The looping scale as an NSFE with two tracks and their names.
    let n = looping_scale();
    let chunk = |id: &[u8], body: &[u8]| { let mut c = (body.len() as u32).to_le_bytes().to_vec(); c.extend(id); c.extend(body); c };
    let mut info = vec![];
    for v in [0x8000u16, 0x8000, 0x8010] { info.extend(v.to_le_bytes()) }
    info.extend([0, 0, 2, 0]);
    let mut f = b"NSFE".to_vec();
    f.extend(chunk(b"INFO", &info));
    f.extend(chunk(b"BANK", &n[0x70..0x78]));
    f.extend(chunk(b"tlbl", b"First\0Second\0"));
    f.extend(chunk(b"DATA", &n[0x80..]));
    f.extend(chunk(b"NEND", &[]));
    let out = check(&f);
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!(out.warnings.iter().any(|w| w.contains("track 1 of 2 (First)")), "{:?}", out.warnings);
    let second = convert(&f, &Options { track: Some(2), ..Options::default() }).unwrap();
    assert!(second.warnings.iter().any(|w| w.contains("track 2 of 2 (Second)")));
    assert!(convert(&f, &Options { track: Some(3), ..Options::default() }).is_err());
}

/// An NSF2 (`flags`: header byte $7C) of an unbanked program, with the scale's tables at $9040 and $9048, INIT
/// at `init` and PLAY at `play`, played at `us` microseconds a frame; `meta`: NSFE chunks after the program.
fn nsf2(flags: u8, init: u16, play: u16, us: u16, prog: &mut Vec<u8>, meta: &[u8]) -> Vec<u8> {
    let (lo, hi) = scale_periods();
    put(prog, 0x9040, &lo);
    put(prog, 0x9048, &hi);
    let mut f = nsf(1, [0; 8], 0, prog);
    (f[5], f[0x7c]) = (2, flags);
    for (o, v) in [(0x0a, init), (0x0c, play), (0x6e, us)] { f[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
    if !meta.is_empty() {
        let n = prog.len() as u32;
        f[0x7d..0x80].copy_from_slice(&n.to_le_bytes()[..3]);
        f.extend_from_slice(meta);
    }
    f
}

/// A non-returning INIT: the first call (Y = $80) sets up and returns; the second (Y = $81) loops for good,
/// playing a frame of the scale whenever PLAY (an NMI, at $8080) has set the flag in $05.
fn nsf2_non_returning(meta: &[u8], flags: u8) -> Vec<u8> {
    let mut p = vec![];
    put(&mut p, 0x8000, &[
        0xc0, 0x81, 0xf0, 0x5c, // CPY #$81; BEQ $8060
        0xa9, 0x0f, 0x8d, 0x15, 0x40, // LDA #$0F; STA $4015
        0xa9, 0x00, 0x85, 0x00, 0x85, 0x01, 0x85, 0x05, // LDA #0; STA $00; STA $01; STA $05
        0x60, // RTS
    ]);
    put(&mut p, 0x8020, SCALE_TICK);
    put(&mut p, 0x8060, &[
        0xa5, 0x05, 0xf0, 0xfc, // wait: LDA $05; BEQ wait
        0xa9, 0x00, 0x85, 0x05, // LDA #0; STA $05
        0x20, 0x20, 0x80, 0x4c, 0x60, 0x80, // JSR tick; JMP wait
    ]);
    put(&mut p, 0x8080, &[0xa9, 0x01, 0x85, 0x05, 0x60]); // PLAY: LDA #1; STA $05; RTS
    nsf2(0x20 | flags, 0x8000, 0x8080, 16639, &mut p, meta)
}

#[test]
fn nsf2_non_returning_init() {
    let out = check(&nsf2_non_returning(&[], 0));
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    let lp = out.loop_secs.expect("a loop");
    assert!((lp - 60.0 * 16639e-6).abs() < 0.01, "the loop is the 60 frames: {lp}");
}

#[test]
fn nsf2_mandatory_chunks() {
    let chunk = |id: &[u8]| { let mut c = 1u32.to_le_bytes().to_vec(); c.extend(id); c.push(0); c };
    let end = [0u8, 0, 0, 0, b'N', b'E', b'N', b'D'];
    // An unknown chunk named in lower case can be skipped; in capitals it is needed to play the file, when the
    // header says the metadata has one (bit 7 of $7C).
    let ok = [chunk(b"abcd"), end.to_vec()].concat();
    let needed = [chunk(b"ABCD"), end.to_vec()].concat();
    check(&nsf2_non_returning(&ok, 0x80));
    check(&nsf2_non_returning(&needed, 0));
    let e = convert(&nsf2_non_returning(&needed, 0x80), &Options::default()).err().expect("an error");
    assert!(e.contains("'ABCD'"), "{e}");
}

/// PLAY suppressed: the music runs on IRQs, from the cycle timer (`timer`, every 29830 cycles) or the APU frame
/// counter (4-step mode); the handler (at $8180, through the vector INIT writes to $FFFE) acknowledges the IRQ
/// and plays a frame of the scale.
fn nsf2_irq(timer: bool) -> Vec<u8> {
    let mut p = vec![];
    let n = 29830u16 - 1;
    let source: Vec<u8> = if timer {
        vec![0xa9, n as u8, 0x8d, 0x1b, 0x40, 0xa9, (n >> 8) as u8, 0x8d, 0x1c, 0x40, 0xa9, 0x01, 0x8d, 0x1d, 0x40] // reload; start
    } else {
        [vec![0xa9, 0x00, 0x8d, 0x17, 0x40], vec![0xea; 10]].concat() // LDA #0; STA $4017 (IRQs on); NOPs
    };
    put(&mut p, 0x8100, &[
        &[0xa9, 0x0f, 0x8d, 0x15, 0x40][..], // LDA #$0F; STA $4015
        &[0xa9, 0x00, 0x85, 0x00, 0x85, 0x01], // LDA #0; STA $00; STA $01
        &[0xa9, 0x80, 0x8d, 0xfe, 0xff, 0xa9, 0x81, 0x8d, 0xff, 0xff], // the IRQ vector: $8180
        &source,
        &[0x58, 0x60], // CLI; RTS
    ].concat());
    put(&mut p, 0x8020, SCALE_TICK);
    let ack: &[u8] = if timer { &[0xad, 0x1d, 0x40] } else { &[0xad, 0x15, 0x40] }; // LDA $401D / LDA $4015
    put(&mut p, 0x8180, &[&[0x48, 0x8a, 0x48][..], ack, &[0x20, 0x20, 0x80, 0x68, 0xaa, 0x68, 0x40]].concat()); // PHA; TXA; PHA; ack; JSR tick; PLA; TAX; PLA; RTI
    nsf2(0x10 | 0x40, 0x8100, 0x8000, 16667, &mut p, &[])
}

#[test]
fn nsf2_irqs() {
    for timer in [true, false] {
        let out = check(&nsf2_irq(timer));
        // (The IRQs come a little after the frames start: the loop, at a frame's start, falls just before the
        // first note's key-on, which then starts the loop's last note and plays on into it.)
        let n = notes(&out.plain, 0);
        assert!(n.windows(5).any(|w| w == ["5c", "5e", "5g", "5a", "6c"]) && n.len() <= 7, "timer: {timer}: {n:?}");
        let lp = out.loop_secs.expect("a loop");
        assert!((lp - 60.0 * 29830.0 / 1789773.0).abs() < 0.02, "the loop is the 60 IRQs: {lp} (timer: {timer})");
    }
}

// ---------------------------------------------------------------------------------------------------------
// GBS: a small sound driver, hand-assembled, that the converter runs on its SM83.

/// A GBS loaded at $0400 (INIT there, PLAY at $0420) that plays the scale on pulse 1, a note every 12 frames
/// (frame counter at $C000, note at $C001), from tables in bank 2 at $4080 and $4088 (bank 1 holds others).
fn gbs_scale(tma: u8, tac: u8) -> Vec<u8> {
    let mut h = vec![0u8; 0x70];
    h[..4].copy_from_slice(b"GBS\x01");
    (h[4], h[5]) = (1, 1);
    for (o, v) in [(6, 0x0400u16), (8, 0x0400), (0x0a, 0x0420), (0x0c, 0xfffe)] { h[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
    (h[0x0e], h[0x0f]) = (tma, tac);
    h[0x10..0x15].copy_from_slice(b"Scale");
    let mut d = vec![0u8; 0x8000 + 0x100 - 0x400];
    let at = |a: usize| a - 0x400;
    let init: &[u8] = &[
        0xaf, 0xea, 0x00, 0xc0, 0xea, 0x01, 0xc0, // XOR A; LD ($C000),A; LD ($C001),A
        0x3e, 0x80, 0xe0, 0x26, 0x3e, 0x77, 0xe0, 0x24, 0x3e, 0x11, 0xe0, 0x25, // NR52 on; NR50; NR51: pulse 1 both sides
        0x3e, 0x02, 0xea, 0x00, 0x20, // LD A,2; LD ($2000),A (bank 2)
        0xc9, // RET
    ];
    let play: &[u8] = &[
        0xfa, 0x00, 0xc0, 0xa7, 0x20, 0x28, // LD A,($C000); AND A; JR NZ,skip
        0x3e, 0x80, 0xe0, 0x11, 0x3e, 0xf0, 0xe0, 0x12, // NR11: 50% duty; NR12: volume 15
        0xfa, 0x01, 0xc0, 0x5f, 0x16, 0x00, // LD A,($C001); LD E,A; LD D,0
        0x21, 0x80, 0x40, 0x19, 0x7e, 0xe0, 0x13, // LD HL,$4080; ADD HL,DE; LD A,(HL); LDH ($13),A
        0x21, 0x88, 0x40, 0x19, 0x7e, 0xf6, 0x80, 0xe0, 0x14, // LD HL,$4088; ADD HL,DE; LD A,(HL); OR $80; LDH ($14),A
        0x7b, 0x3c, 0xfe, 0x05, 0x20, 0x01, 0xaf, 0xea, 0x01, 0xc0, // LD A,E; INC A; CP 5; JR NZ,+1; XOR A; LD ($C001),A
        0xfa, 0x00, 0xc0, 0x3c, 0xfe, 0x0c, 0x20, 0x01, 0xaf, 0xea, 0x00, 0xc0, // skip: frame counter, 0-11
        0xc9, // RET
    ];
    d[at(0x400)..at(0x400) + init.len()].copy_from_slice(init);
    d[at(0x420)..at(0x420) + play.len()].copy_from_slice(play);
    let x: Vec<u16> = SCALE.iter().map(|f| (2048.0 - 131072.0 / f).round() as u16).collect();
    for (bank, (lo, hi)) in [(1, (0xff, 0xff)), (2, (0, 0))] {
        let base = at(bank * 0x4000 + 0x80);
        for k in 0..5 {
            d[base + k] = if bank == 2 { x[k] as u8 } else { lo };
            d[base + 8 + k] = if bank == 2 { (x[k] >> 8) as u8 } else { hi };
        }
    }
    h.extend(d);
    h
}

#[test]
fn gbs_vblank_and_timer() {
    // The vertical blank (59.73 Hz), and the timer at 4096 Hz / (256 - 192) = 64 Hz.
    for (tma, tac, fps) in [(0, 0, 4194304.0 / 70224.0), (192, 4, 64.0)] {
        let out = check(&gbs_scale(tma, tac));
        assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"], "TAC {tac}");
        assert!(out.plain.contains("%1@4"), "50% pulse");
        let lp = out.loop_secs.expect("a loop");
        assert!((lp - 60.0 / fps).abs() < 0.01, "the loop is the 60 frames: {lp} (TAC {tac})");
    }
    let f = gbs_scale(0, 0);
    let second = convert(&f, &Options { track: Some(2), ..Options::default() });
    assert!(second.is_err(), "one track");
}

// ---------------------------------------------------------------------------------------------------------
// SPC: a small sound driver, hand-assembled, that the converter runs on its SPC700.

/// An SPC snapshot: `prog` at $0200 (where the CPU starts), with `data` placed at the given addresses.
fn spc(prog: &[u8], data: &[(usize, &[u8])]) -> Vec<u8> {
    let mut f = vec![0u8; 0x10200];
    f[..33].copy_from_slice(b"SNES-SPC700 Sound File Data v0.30");
    (f[0x21], f[0x22], f[0x23], f[0x24]) = (26, 26, 27, 30);
    (f[0x25], f[0x26], f[0x2a], f[0x2b]) = (0x00, 0x02, 0x02, 0xef);
    let ram = &mut f[0x100..0x10100];
    ram[0x200..0x200 + prog.len()].copy_from_slice(prog);
    for &(at, d) in data { ram[at..at + d.len()].copy_from_slice(d) }
    f
}

/// A driver that keys on the C major scale on voice 0, a note every 25 ticks of timer 0 (100 Hz), and starts
/// over after the fifth: its state comes round every 1.25 s. The sample is a looping 1 kHz square (32 frames at
/// 32 kHz, two BRR blocks).
fn spc_scale() -> Vec<u8> {
    let dsp = |r: u8, v: u8| [0x8f, r, 0xf2, 0x8f, v, 0xf3]; // MOV $F2,#r; MOV $F3,#v
    let mut p = vec![];
    for (r, v) in [(0x5d, 0x03), (0x0c, 127), (0x1c, 127), (0x6c, 0x20), (0x00, 100), (0x01, 100), (0x04, 0), (0x05, 0x8f), (0x06, 0xe0)] { p.extend(dsp(r, v)) }
    p.extend([0x8f, 0x50, 0xfa, 0x8f, 0x01, 0xf1, 0x8f, 0x00, 0x00, 0x8f, 0x00, 0x01]); // timer 0 at 100 Hz; $00 = $01 = 0
    let lp = 0x200 + p.len() as u16;
    p.extend([0xeb, 0xfd, 0xf0, 0xfc]); // loop: MOV Y,$FD; BEQ loop
    p.extend([0xab, 0x01, 0xe4, 0x01, 0x68, 25]); // INC $01; MOV A,$01; CMP A,#25
    let bne = p.len();
    p.extend([0xd0, 0x00]); // BNE loop
    p.extend([0x8f, 0x00, 0x01, 0xf8, 0x00]); // MOV $01,#0; MOV X,$00
    p.extend([0xf5, 0x00, 0x04, 0x8f, 0x02, 0xf2, 0xc4, 0xf3]); // MOV A,$0400+X; MOV $F2,#2; MOV $F3,A
    p.extend([0xf5, 0x08, 0x04, 0x8f, 0x03, 0xf2, 0xc4, 0xf3]); // MOV A,$0408+X; MOV $F2,#3; MOV $F3,A
    p.extend(dsp(0x4c, 0x01)); // KON voice 0
    p.extend([0x3d, 0xc8, 0x05, 0xd0, 0x02, 0xcd, 0x00, 0xd8, 0x00]); // INC X; CMP X,#5; BNE +2; MOV X,#0; MOV $00,X
    let bra = p.len();
    p.extend([0x2f, 0x00]); // BRA loop
    let rel = |from: usize| (lp as i32 - (0x200 + from as i32 + 2)) as i8 as u8;
    (p[bne + 1], p[bra + 1]) = (rel(bne), rel(bra));
    let pitch: Vec<u16> = SCALE.iter().map(|f| (4096.0 * f / 1000.0f64).round() as u16).collect();
    let (lo, hi): (Vec<u8>, Vec<u8>) = pitch.iter().map(|&p| (p as u8, (p >> 8) as u8)).unzip();
    let mut brr = vec![0xa0];
    brr.extend([0x77; 8]);
    brr.push(0xa3);
    brr.extend([0x99; 8]);
    spc(&p, &[(0x300, &[0x00, 0x05, 0x00, 0x05]), (0x400, &lo), (0x408, &hi), (0x500, &brr)])
}

#[test]
fn spc_loops_where_its_state_repeats() {
    let out = check(&spc_scale());
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!(out.plain.contains("#PCMB") && out.plain.contains("%7@0"), "the BRR sample, embedded");
    let lp = out.loop_secs.expect("a loop");
    assert!((lp - 1.25).abs() < 0.02, "the loop is the five notes: {lp}");
    assert_eq!(render(&out.plain, 4), render(&out.mml, 4), "written MML must sound like the plain conversion, across the loop too");
}

#[test]
fn spc_sample_plays_at_its_pitch() {
    // The first note (C4, 261.63 Hz) as SiON plays it: its period, from zero crossings.
    let out = check(&spc_scale());
    let audio = render(&out.plain, 1);
    let left: Vec<f32> = audio.iter().step_by(2).copied().collect();
    let seg = &left[1000..10000];
    // (Rising crossings with hysteresis: the softened square ripples near zero.)
    let thr = seg.iter().fold(0f32, |m, v| m.max(v.abs())) * 0.5;
    let (mut ups, mut high) = (0, seg[0] > 0.0);
    for &v in seg { if !high && v > thr { ups += 1; high = true } else if high && v < -thr { high = false } }
    let hz = ups as f64 * sion::RATE as f64 / seg.len() as f64;
    assert!((hz - 261.63).abs() < 3.0, "C4: {hz} Hz");
}

/// A table-driven driver: DSP registers set first (`init`), timer 0 at `target` (8 kHz / target, 0 = 256), then
/// the `events` (register, value, ticks to wait after it), round and round. Voice 0 plays the 1 kHz square of
/// `spc_scale` from sample directory entry 0. `regs`: the DSP registers in the snapshot itself.
fn spc_table(init: &[(u8, u8)], target: u8, events: &[(u8, u8, u8)], regs: &[(u8, u8)]) -> Vec<u8> {
    let dsp = |r: u8, v: u8| [0x8f, r, 0xf2, 0x8f, v, 0xf3]; // MOV $F2,#r; MOV $F3,#v
    let mut p = vec![];
    for &(r, v) in init { p.extend(dsp(r, v)) }
    p.extend([0x8f, target, 0xfa, 0x8f, 0x01, 0xf1, 0xcd, 0x00]); // timer 0; MOV X,#0
    let next = p.len();
    p.extend([0xf5, 0x00, 0x06, 0x68, 0xff, 0xd0, 0x04, 0xcd, 0x00, 0x2f, 0x00]); // MOV A,$0600+X; CMP A,#$FF; BNE body; MOV X,#0; BRA next
    let bra = p.len() - 2;
    // body: MOV $F2,A; INC X; MOV A,$0600+X; MOV $F3,A; INC X; MOV A,$0600+X; INC X; MOV $00,A
    p.extend([0xc4, 0xf2, 0x3d, 0xf5, 0x00, 0x06, 0xc4, 0xf3, 0x3d, 0xf5, 0x00, 0x06, 0x3d, 0xc4, 0x00]);
    let wait = p.len();
    p.extend([0xe4, 0x00, 0xf0, 0x00]); // wait: MOV A,$00; BEQ next
    let tick = p.len();
    p.extend([0xeb, 0xfd, 0xf0, 0x00, 0x8b, 0x00, 0x2f, 0x00]); // tick: MOV Y,$FD; BEQ tick; DEC $00; BRA wait
    let rel = |from: usize, to: usize| (to as i32 - (from as i32 + 2)) as i8 as u8;
    (p[bra + 1], p[wait + 3], p[tick + 3], p[tick + 7]) = (rel(bra, next), rel(wait + 2, next), rel(tick + 2, tick), rel(tick + 6, wait));
    let mut table: Vec<u8> = events.iter().flat_map(|&(r, v, w)| [r, v, w]).collect();
    table.push(0xff);
    let mut brr = vec![0xa0];
    brr.extend([0x77; 8]);
    brr.push(0xa3);
    brr.extend([0x99; 8]);
    let mut f = spc(&p, &[(0x300, &[0x00, 0x05, 0x00, 0x05]), (0x500, &brr), (0x600, &table)]);
    for &(r, v) in regs { f[0x10100 + r as usize] = v }
    f
}

/// Voice 0 at 1 kHz (P = $1000) and full volume, echo off, sample directory at $0300.
const VOICE0: [(u8, u8); 8] = [(0x5d, 0x03), (0x0c, 127), (0x1c, 127), (0x6c, 0x20), (0x00, 100), (0x01, 100), (0x02, 0x00), (0x03, 0x10)];

/// Level (dB) of the left channel in windows of `w` seconds.
fn levels(audio: &[f32], w: f64) -> Vec<f64> {
    let n = (w * sion::RATE as f64) as usize;
    audio.chunks(2 * n).map(|c| 10.0 * (c.iter().step_by(2).map(|&x| (x as f64).powi(2)).sum::<f64>() / n as f64 + 1e-12).log10()).collect()
}

#[test]
fn spc_long_decay_keeps_its_level() {
    // One note every 8.16 s (255 ticks of 31.25 Hz) that sustains with the exponential sustain rate 8 (a step
    // every 384 samples), about 34 dB down by the next. The DSP's own steps (-1, then -1/256 of the level) fall
    // faster as it goes down; SiON's are a fixed number of decibels: the converter fits two of them (decay and
    // sustain) to the curve, at the note's key (SiON's rates rise with it).
    let mut init = VOICE0.to_vec();
    init.extend([(0x04, 0), (0x05, 0x8f), (0x06, 0xe8)]);
    let out = check(&spc_table(&init, 0, &[(0x4c, 0x01, 255)], &[]));
    let lv = levels(&render(&out.plain, 8), 0.25);
    let dsp: Vec<f64> = (0..32).map(|k| {
        let mut e = 0x7ffi32;
        for _ in 0..((k as f64 + 0.5) * 0.25 * 32000.0 / 384.0) as usize { e -= 1; e -= e >> 8 }
        20.0 * (e as f64 / 2047.0).log10()
    }).collect();
    let off = lv[1] - dsp[1];
    let worst = |floor: f64| (1..31).filter(|&k| dsp[k] > floor).map(|k| (lv[k] - off - dsp[k]).abs()).fold(0.0, f64::max);
    assert!(worst(-15.0) < 0.5, "within 0.5 dB of the DSP's decay down to -15 dB: off by {:.2}", worst(-15.0));
    assert!(worst(-24.0) < 1.5, "within 1.5 dB down to -24 dB: off by {:.2}", worst(-24.0));
}

#[test]
fn spc_snapshot_keys_on_its_voices() {
    // The snapshot's own KON register keys voice 0 on as it loads (as SPC players do); the driver never does.
    let mut regs = VOICE0.to_vec();
    regs.extend([(0x04, 0), (0x05, 0x8f), (0x06, 0xe0), (0x4c, 0x01)]);
    let out = check(&spc_table(&[], 0x50, &[(0x5c, 0x00, 200)], &regs));
    // (Held across the loop point: a slur into it.)
    let n = notes(&out.plain, 0);
    assert!(!n.is_empty() && n.iter().all(|n| n == "6b"), "the snapshot's note (1 kHz): {n:?}");
    let t = out.plain.split(";\n").find(|t| !t.starts_with('#')).unwrap();
    assert!(t.find('o').unwrap() < t.find('r').unwrap_or(usize::MAX), "it starts at once: {t:.80}");
}

#[test]
fn spc_key_offs_are_gate_times() {
    // A scale whose notes, 25 and 15 ticks apart by turns (250 and 150 ms), are keyed off 5 ticks (50 ms) before
    // the next: the readable MML (bars of 50 ms rows) keys them off with `@q` instead of a rest after every note.
    let mut init = VOICE0.to_vec();
    init.extend([(0x04, 0), (0x05, 0x8f), (0x06, 0xe0)]);
    let mut ev = vec![];
    for (i, f) in SCALE.iter().chain(SCALE.iter().rev().skip(1)).enumerate() {
        let p = (4096.0 * f / 1000.0f64).round() as u16;
        ev.extend([(0x02, p as u8, 0), (0x03, (p >> 8) as u8, 0), (0x5c, 0x00, 0), (0x4c, 0x01, if i % 2 == 0 { 20 } else { 10 }), (0x5c, 0x01, 5)]);
    }
    let out = check(&spc_table(&init, 0x50, &ev, &[]));
    // (The loop starts on the row after the first C starts: that note is slurred across the loop point.)
    let mut n = notes(&out.plain, 0);
    n.dedup();
    assert_eq!(n[..9], ["5c", "5e", "5g", "5a", "6c", "5a", "5g", "5e", "5c"]);
    let body: String = out.mml.split(';').map(str::trim).filter(|t| !t.starts_with('#')).flat_map(|t| t.lines().filter(|l| !l.starts_with("//"))).collect();
    assert!(out.mml.contains("\n// Track 1"), "written by bars");
    assert!(body.contains("@q"), "gated with @q: {body:.300}");
    assert!(body.matches('r').count() < 4, "no rest after each note: {body:.300}");
}

/// Voice 0 (silent, VOL 0) modulating voice 1's pitch (PMON), both the square of `spc_table` at full sustain:
/// the modulator at P = `pm`, the carrier at `pc`. The DSP: the carrier's rate × (1 + the modulator's output).
fn spc_pmon(pm: u16, pc: u16) -> Vec<u8> {
    let init = [(0x5d, 0x03), (0x0c, 127), (0x1c, 127), (0x6c, 0x20), (0x2d, 0x02),
        (0x00, 0), (0x01, 0), (0x02, pm as u8), (0x03, (pm >> 8) as u8), (0x04, 0), (0x05, 0x8f), (0x06, 0xe0),
        (0x10, 100), (0x11, 100), (0x12, pc as u8), (0x13, (pc >> 8) as u8), (0x14, 0), (0x15, 0x8f), (0x16, 0xe0)];
    spc_table(&init, 0, &[(0x4c, 0x03, 255)], &[])
}

/// Level (linear) of the left channel at `hz`, over `x` (a single-bin DFT, Hann window).
fn bin(x: &[f32], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n).cos();
        let p = 2.0 * std::f64::consts::PI * hz * i as f64 / sion::RATE as f64;
        (re, im) = (re + v as f64 * w * p.cos(), im - v as f64 * w * p.sin());
    }
    (re * re + im * im).sqrt()
}

#[test]
fn spc_pitch_modulation_through_a_pipe() {
    // A 62.5 Hz modulator under a 500 Hz carrier: the carrier's sidebands (500 ± 62.5k Hz) as frequency modulation
    // by the modulator's square makes them (simulated here at the DSP's rate), within 2 dB.
    let out = check(&spc_pmon(0x0100, 0x0800));
    assert!(out.mml.contains("@o1,0") && out.mml.contains("@i"), "a modulator copy and a carrier wired by a pipe");
    assert!(out.warnings.iter().any(|w| w.contains("PMON") && w.contains("pipe")), "{:?}", out.warnings);
    let audio = render(&out.plain, 3);
    let left: Vec<f32> = audio.iter().step_by(2).copied().collect();
    let got = &left[sion::RATE as usize..sion::RATE as usize + 32768];
    // (The DSP's output for the square: 7 << 10 >> 1, doubled, of 32768.)
    let a = 7168.0 / 32768.0;
    let mut ph = 0.0f64;
    let want: Vec<f32> = (0..32768).map(|i| {
        let t = i as f64 / sion::RATE as f64;
        let m = if (t * 62.5).fract() < 0.5 { a } else { -a };
        ph += 500.0 * (1.0 + m) / sion::RATE as f64;
        (2.0 * std::f64::consts::PI * ph).sin() as f32
    }).collect();
    for k in [-2i32, -1, 1, 2] {
        let hz = 500.0 + 62.5 * k as f64;
        let (g, w) = (20.0 * (bin(got, hz) / bin(got, 500.0)).log10(), 20.0 * (bin(&want, hz) / bin(&want, 500.0)).log10());
        assert!((g - w).abs() < 2.0, "sideband {k}: {g:.1} dB against {w:.1} dB");
    }
}

#[test]
fn spc_slow_pitch_modulation_is_a_vibrato() {
    // A 7.8 Hz modulator is a vibrato: SiON's pitch LFO in its shape, swinging the carrier's frequency by
    // × (1 ± 0.219) as on the DSP (a square: two pitches).
    let out = check(&spc_pmon(0x0020, 0x0800));
    assert!(out.mml.contains("@lfo") && out.mml.contains("mp"), "a pitch LFO");
    let audio = render(&out.plain, 3);
    let left: Vec<f32> = audio.iter().step_by(2).copied().collect();
    // Periods between rising zero crossings (with hysteresis), over a second.
    let x = &left[sion::RATE as usize..2 * sion::RATE as usize];
    let thr = x.iter().fold(0f32, |m, v| m.max(v.abs())) * 0.5;
    let (mut ups, mut high) = (vec![], x[0] > 0.0);
    for (i, &v) in x.iter().enumerate() { if !high && v > thr { ups.push(i); high = true } else if high && v < -thr { high = false } }
    let mut hz: Vec<f64> = ups.windows(2).map(|w| sion::RATE as f64 / (w[1] - w[0]) as f64).collect();
    hz.sort_by(f64::total_cmp);
    let (lo, hi) = (hz[hz.len() / 10], hz[hz.len() * 9 / 10]);
    let a = 7168.0 / 32768.0;
    assert!((hi / lo / ((1.0 + a) / (1.0 - a)) - 1.0).abs() < 0.08, "{lo:.0}..{hi:.0} Hz");
    assert!((hi / 500.0 / (1.0 + a) - 1.0).abs() < 0.05, "top {hi:.0} Hz");
}

// ---------------------------------------------------------------------------------------------------------
// GYM and S98: register logs, read through the VGM path.

/// SN76489 tone `f` on channel 0 at full volume, as (register-less) data bytes.
fn sn_tone(f: f64) -> [u8; 3] {
    let n = (3579545.0 / (32.0 * f)).round() as u32;
    [0x80 | (n & 15) as u8, (n >> 4) as u8 & 0x3f, 0x90]
}

/// A GYM stream: the scale on the PSG, 12 frames a note and 12 of rest.
fn gym_scale() -> Vec<u8> {
    let mut b = vec![];
    for f in SCALE {
        for x in sn_tone(f) { b.extend([3, x]) }
        b.extend([0; 12]);
        b.extend([3, 0x9f]);
        b.extend([0; 12]);
    }
    b
}

fn gymx(loop_start: u32, body: &[u8]) -> Vec<u8> {
    let mut d = b"GYMX".to_vec();
    d.resize(0x1a4, 0);
    d.extend(loop_start.to_le_bytes());
    d.extend(0u32.to_le_bytes());
    d.extend_from_slice(body);
    d
}

#[test]
fn gym_psg() {
    // Loop from the third note (frame 48, counted from 1 as libgme does).
    let out = check(&gymx(49, &gym_scale()));
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!((out.secs - 2.0).abs() < 1e-6 && (out.loop_secs.unwrap() - 1.2).abs() < 1e-6, "{} {:?}", out.secs, out.loop_secs);
    // Without the header: recognized from its commands, the same song without a loop.
    let bare = check(&gym_scale());
    assert_eq!(notes(&bare.plain, 0), notes(&out.plain, 0));
    assert!(bare.loop_secs.is_none());
}

#[test]
fn gym_dac_samples_repeat() {
    // The same 400-byte DAC sound three times (one frame of it each time), and a different one: the repeats share
    // one sample.
    let sound = |seed: u32| {
        let mut x = seed;
        (0..400).map(|_| { x = x.wrapping_mul(1103515245).wrapping_add(12345); (x >> 24) as u8 | 1 }).collect::<Vec<u8>>()
    };
    let mut b = vec![1, 0x2b, 0x80, 1, 0xb6, 0xc0];
    for seed in [3, 3, 3, 5] {
        for x in sound(seed) { b.extend([1, 0x2a, x]) }
        b.extend([0; 20]);
    }
    let out = check(&gymx(0, &b));
    // (Each sound is 400 bytes, about 535 characters of base64: stored once each, not four times.)
    let stored: usize = out.plain.lines().filter(|l| l.starts_with("#PCMB")).map(|l| l.len()).sum();
    assert!(stored > 1000 && stored < 1300, "the repeats share their sample: {stored} characters of samples");
    let t = out.plain.split(";\n").find(|t| t.contains("%7")).unwrap();
    assert_eq!(t.matches("o5c").count(), 4, "four hits: {t}");
    assert_eq!(t.matches("@ph400").count(), 1, "only the new sound reads past the first: {t}");
}

/// An S98 v3 file: the devices (type, clock), the commands (ended with 0xfd), and the loop point's offset in them.
fn s98(devs: &[(u32, u32)], body: &[u8], lp: Option<usize>) -> Vec<u8> {
    let data = 0x20 + 16 * devs.len();
    let mut d = b"S983".to_vec();
    for v in [1, 60, 0, 0, data as u32, lp.map_or(0, |l| (data + l) as u32), devs.len() as u32] { d.extend((v as u32).to_le_bytes()) }
    for &(t, c) in devs { for v in [t, c, 0, 0] { d.extend(v.to_le_bytes()) } }
    d.extend_from_slice(body);
    d.push(0xfd);
    d
}

#[test]
fn s98_psg() {
    // Device 1 is the SN76489 (device 0 an OPLL, which isn't converted). Ticks are 1/60 s; 0xfe waits n + 2.
    let mut b = vec![];
    let mut lp = None;
    for (k, f) in SCALE.into_iter().enumerate() {
        if k == 2 { lp = Some(b.len()) }
        for x in sn_tone(f) { b.extend([2, 0, x]) }
        b.extend([0xfe, 10]);
        b.extend([2, 0, 0x9f, 0xfe, 9, 0xff]);
    }
    let out = convert(&s98(&[(6, 3579545), (16, 3579545)], &b, lp), &Options::default()).unwrap();
    assert_eq!(render(&out.plain, 60), render(&out.mml, 60));
    assert_eq!(notes(&out.plain, 0), ["5c", "5e", "5g", "5a", "6c"]);
    assert!((out.secs - 2.0).abs() < 1e-6 && (out.loop_secs.unwrap() - 1.2).abs() < 1e-6, "{} {:?}", out.secs, out.loop_secs);
    assert!(out.warnings.iter().any(|w| w.contains("YM2413")), "{:?}", out.warnings);
}

#[test]
fn s98_opna_adpcm_from_memory_writes() {
    // An S98 v1 file (one YM2608, the default) that writes 64 bytes of ADPCM-B data to the chip's RAM, then plays
    // them; and an SSG tone.
    let mut d = b"S981".to_vec();
    for v in [10u32, 0, 0, 0, 0x20, 0, 0] { d.extend(v.to_le_bytes()) }
    let w = |d: &mut Vec<u8>, port: u8, reg: u8, val: u8| d.extend([port, reg, val]);
    for (r, v) in [(0x00, 0x01), (0x00, 0x60), (0x01, 0x02), (0x02, 0), (0x03, 0), (0x04, 1), (0x05, 0)] { w(&mut d, 1, r, v) }
    for i in 0..64u8 { w(&mut d, 1, 0x08, if i % 4 < 2 { 0x77 } else { 0xff }) }
    w(&mut d, 1, 0x00, 0x00);
    for (r, v) in [(0x01, 0xc2), (0x09, 0x00), (0x0a, 0x40), (0x0b, 0xff), (0x00, 0xa0)] { w(&mut d, 1, r, v) }
    // SSG channel A: A4 (tone period clock / 4 / 16 / 440... at 7987200 / 4 = 1996800 Hz: 284).
    for (r, v) in [(0x00, 284u32 as u8), (0x01, (284 >> 8) as u8), (0x07, 0x3e), (0x08, 0x0f)] { w(&mut d, 0, r, v) }
    d.extend([0xfe, 28]);
    w(&mut d, 0, 0x08, 0);
    d.extend([0xff, 0xfd]);
    let out = check(&d);
    assert!(out.plain.contains("#PCMB"), "the ADPCM written to RAM is played as a sample");
    assert!(out.plain.contains("%7"));
    assert!((out.secs - 0.31).abs() < 0.02, "{}", out.secs);
}



/// A four-bar phrase heard three times, with other bars between (P X P Y P), is one macro of four lines, not four
/// macros of a bar each: and the result still sounds like the plain conversion.
#[test]
fn repeated_phrase_is_one_macro() {
    let tone = |b: &mut Vec<u8>, hz: f64| { let n = (3579545.0 / (32.0 * hz)).round() as u32; b.extend([0x50, 0x80 | (n & 15) as u8, 0x50, (n >> 4) as u8 & 0x3f]) };
    let bar = |b: &mut Vec<u8>, k: usize| for i in 0..16 {
        tone(b, SCALE[(i * (k + 1) + k) % 5] * if (i + k) % 3 == 0 { 2.0 } else { 1.0 });
        b.extend([0x50, 0x90]);
        frames(b, 5);
        b.extend([0x50, 0x9f]);
        frames(b, 1);
    };
    let mut b = vec![];
    for part in [[0, 1, 2, 3].as_slice(), &[4], &[0, 1, 2, 3], &[5], &[0, 1, 2, 3]] { for &k in part { bar(&mut b, k) } }
    let out = check(&vgm(&[(0x0c, 3579545)], &b));
    // (A macro whose body runs over more than one line: `#A=...\n...;`.)
    let multi = out.mml.split("\n#").filter_map(|d| d.split_once('=')).filter(|(n, _)| n.len() == 1).any(|(_, body)| body.split(';').next().is_some_and(|x| x.contains('\n')));
    assert!(multi, "the phrase should be one macro:\n{}", out.mml);
}
