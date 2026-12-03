//! Protocol tests against Contour's reference captures (test/vectors, from github.com/Chronosauros/contour,
//! Apache-2.0), plus simulated send/verify round trips for every DAC in the catalog.

use kurva_core::codecs::{parse_apo, parse_json_eq, to_apo};
use kurva_core::devices::{by_id, devices, Family};
use kurva_core::dsp::{eq_curve, log_grid};
use kurva_core::fiio::{self, Codec};
use kurva_core::hid::spaced_hex;
use kurva_core::model::{Band, FilterType::*, PreampMode, Profile};
use kurva_core::sim::SimLink;
use kurva_core::walkplay::{self as wp, PlanBand};
use pollster::block_on;

fn vector(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../test/vectors/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn backup() -> serde_json::Value {
    serde_json::from_str(&vector("device-backup-2026-09-25.json")).unwrap()
}

fn no_progress(_: usize, _: usize, _: &str) {}

#[test]
fn walkplay_biquad_bytes_equal_the_protocol_micros_stored_bytes() {
    for f in backup()["filters"].as_array().unwrap() {
        let r = &f["raw"];
        let bytes = wp::compute_iir(
            r["freq"].as_f64().unwrap(),
            r["gain_x256"].as_f64().unwrap() / 256.0,
            r["q_x256"].as_f64().unwrap() / 256.0,
            r["type"].as_u64().unwrap() as u8,
            96000.0,
            false,
        )
        .unwrap();
        assert_eq!(spaced_hex(&bytes), r["biquad_hex"].as_str().unwrap(), "band {}", f["index"]);
    }
}

#[test]
fn walkplay_write_and_commit_reports_reproduce_the_devicepeq_dry_run_byte_for_byte() {
    let b = backup();
    let tx: Vec<String> =
        vector("dry-run-devicepeq.log").lines().filter(|l| l.contains("TX")).map(|l| l.split("not sent) ").nth(1).unwrap().trim().to_string()).collect();
    let mk = |modified: bool| -> Vec<PlanBand> {
        b["filters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                let r = &f["raw"];
                let index = f["index"].as_u64().unwrap() as u8;
                PlanBand {
                    index,
                    freq: r["freq"].as_f64().unwrap(),
                    gain: if index == 0 && modified { -0.5 } else { r["gain_x256"].as_f64().unwrap() / 256.0 },
                    q: r["q_x256"].as_f64().unwrap() / 256.0,
                    code: r["type"].as_u64().unwrap() as u8,
                    q_scale: 1.0,
                    rate: 96000.0,
                    wrap: false,
                }
            })
            .collect()
    };
    let micro = by_id("crinear-protocol-micro").unwrap();
    let mut steps = wp::write_steps(micro, &wp::Plan { bands: mk(true), preamp: 0.0, warnings: vec![] }, 0, None).unwrap();
    steps.extend(wp::write_steps(micro, &wp::Plan { bands: mk(false), preamp: 0.0, warnings: vec![] }, 0, None).unwrap());
    assert_eq!(steps.len(), tx.len());
    for (i, s) in steps.iter().enumerate() {
        assert_eq!(format!("4b {}", spaced_hex(&s.data)), tx[i], "report {i}");
    }
}

#[test]
fn fiio_frames_sequence_and_crc_match_the_ka15_capture() {
    let c = Codec::new(by_id("fiio-ka15").unwrap());
    assert_eq!(spaced_hex(&c.query(fiio::NAME, &[0])), "bb 0b 00 00 30 01 00 d7 ee");
    c.seq.set(0x03);
    assert_eq!(spaced_hex(&c.query(fiio::SLOT, &[])), "bb 0b 00 03 16 00 2d ee");
    c.seq.set(0x1d);
    assert_eq!(spaced_hex(&c.set(fiio::SLOT, &[7])), "aa 0a 00 1d 16 01 07 45 ee");
    c.seq.set(0x13);
    assert_eq!(spaced_hex(&c.set(fiio::BAND, &[0, 0x00, 0x2a, 0x00, 0x14, 0x00, 0x3c, 0])), "aa 0a 00 13 15 08 00 00 2a 00 14 00 3c 00 71 ee");
    c.seq.set(0x22);
    assert_eq!(spaced_hex(&c.set(fiio::SAVE, &[7])), "aa 0a 00 22 19 01 07 c8 ee");
}

fn manual(preamp: f64, bands: Vec<Band>) -> Profile {
    Profile { preamp_mode: PreampMode::Manual, preamp, bands, ..Profile::new("t") }
}

#[test]
fn fiio_plan_ka15_registers() {
    let d = by_id("fiio-ka15").unwrap();
    let p = fiio::plan(d, &manual(-12.0, vec![Band::new(PK, 20.0, 4.2, 0.6), Band::new(LS, 105.0, 3.0, 0.7)]), 7).unwrap();
    assert_eq!(p.preamp10, 0);
    assert_eq!(p.bands[0], fiio::Reg { index: 0, gain10: 42, freq: 20, q100: 60, kind: 0 });
    assert_eq!(p.bands[1].q100, 99); // 0.7 x sqrt2 = 0.99
    assert_eq!(p.bands.len(), 10);
    assert_eq!(p.bands[9], fiio::Reg { index: 9, gain10: 0, freq: 100, q100: 100, kind: 0 });
}

#[test]
fn micro_high_shelf_goes_out_as_an_inverted_low_shelf_plus_preamp() {
    let d = by_id("crinear-protocol-micro").unwrap();
    let p = wp::plan(d, &manual(-6.0, vec![Band::new(HS, 8000.0, 4.0, 0.7)])).unwrap();
    assert_eq!(p.bands[0].code, 1);
    assert_eq!(p.bands[0].gain, -4.0);
    assert_eq!(p.preamp, -2.0);
    let g = log_grid(64, 20.0, 20000.0);
    let a = eq_curve(&[Band::new(HS, 8000.0, 4.0, 0.7)], &g, d.shelf_form);
    let b = eq_curve(&[Band::new(LS, 8000.0, -4.0, 0.7)], &g, d.shelf_form);
    for (x, y) in a.iter().zip(&b) {
        assert!((x - (y + 4.0)).abs() < 1e-6);
    }
}

#[test]
fn simulated_send_and_verify_on_every_dac() {
    for d in devices() {
        let link = SimLink::new(d);
        let mut bands = vec![Band::new(LS, 105.0, 5.0, 0.7), Band::new(PK, 3000.0, -3.5, 2.0), Band::new(PK, 6500.0, 2.0, 4.0)];
        bands.truncate(d.bands);
        let prof = Profile { bands: bands.clone(), ..Profile::new("t") };
        if d.family == Family::MoondropGen1 {
            // Write only: the send must go through, but there is nothing to read back.
            let w = block_on(kurva_core::gen1::Session::new(d, &link).write(&prof, &no_progress)).unwrap();
            assert_eq!(w.len(), 1, "{}", d.name);
            continue;
        }
        let back = if d.family == Family::WalkPlay {
            let s = wp::Session::new(d, &link);
            let r = block_on(s.write(&prof, &no_progress)).unwrap();
            assert!(r.ok, "{}: {:?}", d.name, r.problems);
            wp::to_profile(d, &block_on(s.read()).unwrap())
        } else {
            let s = fiio::Session::new(d, &link);
            let r = block_on(s.write(&prof, d.slots.user.last().copied(), &no_progress)).unwrap();
            if d.disconnect_on_save {
                assert!(r.pending);
                continue;
            }
            assert!(r.ok, "{}: {:?}", d.name, r.problems);
            fiio::to_profile(d, &block_on(s.read()).unwrap())
        };
        assert_eq!(back.bands.len(), bands.len(), "{}", d.name);
        for (b, e) in back.bands.iter().zip(&bands) {
            assert_eq!(b.freq, e.freq);
            assert!((b.gain - e.gain).abs() < 0.11, "{}", d.name);
            assert!((b.q - e.q).abs() < 0.02, "{}: {} vs {}", d.name, b.q, e.q);
        }
    }
}

#[test]
fn apo_text_parse_two_channel_and_export_round_trip() {
    let a = parse_apo(&vector("autoeq-parametric.txt")).unwrap();
    assert_eq!(a.preamp, -6.3);
    assert_eq!(a.bands.len(), 5);
    assert_eq!(a.bands[0].kind, LS);
    assert_eq!(a.bands[4].kind, HS);
    let two = parse_apo(&vector("squig-two-channel.txt")).unwrap();
    assert_eq!(two.preamp, -4.2);
    assert!(!two.bands[3].enabled);
    assert_eq!(two.bands.len(), 5);
    let p = manual(a.preamp, a.bands.clone());
    let again = parse_apo(&to_apo(&p, p.preamp)).unwrap();
    let key = |b: &Band| (b.kind, b.freq.round(), b.gain);
    assert_eq!(again.bands.iter().map(key).collect::<Vec<_>>(), a.bands.iter().map(key).collect::<Vec<_>>());
}

fn three_slots(d: &'static kurva_core::devices::Device, link: &SimLink) -> (u8, u8, u8) {
    let s = fiio::Session::new(d, link);
    let u = &d.slots.user;
    let (a, b, c) = (u[0], u[1], u[2]);
    for (slot, g) in [(a, -2.0), (b, -4.0), (c, -6.0)] {
        block_on(s.write(&manual(-6.0, vec![Band::new(PK, 1000.0, g, 1.0)]), Some(slot), &no_progress)).unwrap();
    }
    block_on(s.select(b)).unwrap();
    (a, b, c)
}

#[test]
fn read_slots_imports_every_requested_user_slot_and_restores_the_active_one() {
    for id in ["fiio-ka15", "snowsky-melody", "fiio-k13-r2r"] {
        let d = by_id(id).unwrap();
        let link = SimLink::new(d);
        let (a, b, c) = three_slots(d, &link);
        let s = fiio::Session::new(d, &link);
        let got = block_on(s.read_slots(&[a, c], &no_progress)).unwrap();
        assert_eq!(got.iter().map(|x| x.0).collect::<Vec<_>>(), vec![a, c], "{id}");
        assert_eq!(got.iter().map(|x| fiio::to_profile(d, &x.2).bands[0].gain).collect::<Vec<_>>(), vec![-2.0, -6.0], "{id}");
        assert_eq!(link.sim.borrow().active, b, "{id}: active slot restored");
    }
}

#[test]
fn read_slots_refuses_to_label_data_when_the_dac_changes_slot_mid_read() {
    let d = by_id("fiio-ka15").unwrap();
    let link = SimLink::new(d);
    let (a, b, c) = three_slots(d, &link);
    // Someone presses the DAC's EQ button: right after the app selects slot c, the first band query lands while
    // the DAC has already moved on to slot a.
    let mut armed = false;
    *link.hook.borrow_mut() = Some(Box::new(move |sim, f| {
        if f[0] == 0xAA && f[4] == fiio::SLOT && f[6] == c {
            armed = true;
        } else if armed && f[0] == 0xBB && f[4] == fiio::BAND {
            armed = false;
            sim.active = a;
        }
    }));
    let s = fiio::Session::new(d, &link);
    let err = block_on(s.read_slots(&[c], &no_progress)).err().expect("must stop instead of importing");
    assert!(err.to_string().to_lowercase().contains("slot"), "{err}");
    assert_eq!(link.sim.borrow().active, b, "original slot restored");
}

#[test]
fn slot_rename_is_stored_and_read_back() {
    let d = by_id("snowsky-melody").unwrap();
    let link = SimLink::new(d);
    let s = fiio::Session::new(d, &link);
    assert_eq!(block_on(s.rename(161, "Señor ie-900!")).unwrap(), "SENORIE9");
    assert_eq!(block_on(s.read()).unwrap().names.get(&161).map(String::as_str), Some("SENORIE9"));
}

#[test]
fn json_import_falls_back_past_null_fields_like_js() {
    let p = parse_json_eq(
        r#"{"preamp":null,"pregain":-3,"filters":[
            {"type":null,"filterType":"LSQ","freq":null,"frequency":105,"gain":null,"gainDb":6,"q":null,"Q":0.7},
            {"type":"","filterType":"HS","fc":8000,"gain":null}
        ]}"#,
    )
    .unwrap();
    assert_eq!(p.preamp, -3.0);
    assert_eq!(p.bands.len(), 2);
    let b = &p.bands[0];
    assert_eq!((b.kind, b.freq, b.gain, b.q), (LS, 105.0, 6.0, 0.7));
    let b = &p.bands[1];
    assert_eq!((b.kind, b.freq, b.gain, b.q), (HS, 8000.0, 0.0, 0.707));
}

#[test]
fn json_import_reads_disabled_with_js_truthiness() {
    let p = parse_json_eq(
        r#"[{"freq":100,"disabled":0},{"freq":200,"disabled":""},{"freq":300,"disabled":null},
            {"freq":400,"disabled":1},{"freq":500,"disabled":"yes"},{"freq":600,"disabled":true},
            {"freq":700,"enabled":false},{"freq":800,"enabled":0}]"#,
    )
    .unwrap();
    let on: Vec<bool> = p.bands.iter().map(|b| b.enabled).collect();
    assert_eq!(on, [true, true, true, false, false, false, false, true]);
}

#[test]
fn apo_import_accepts_runs_of_whitespace() {
    let p = parse_apo("Preamp: -3 dB\nFilter 1: ON  PK   Fc 1000 Hz Gain -3 dB Q 1\nFilter 2:\tON\tLSC\tFc 105 Hz Gain 6 dB Q 0.7\n").unwrap();
    assert_eq!(p.bands.len(), 2);
    assert_eq!((p.bands[0].kind, p.bands[0].freq, p.bands[0].gain), (PK, 1000.0, -3.0));
    assert_eq!((p.bands[1].kind, p.bands[1].freq, p.bands[1].gain), (LS, 105.0, 6.0));
}

#[test]
fn short_replies_give_an_error_not_a_panic() {
    for d in devices() {
        // FiiO reports end well before 30 bytes, so only the shorter cuts apply to it.
        let cuts: &[usize] = if d.family == Family::Fiio { &[3, 5, 7, 13] } else { &[3, 5, 7, 13, 30, 35] };
        for &n in cuts {
            let link = SimLink::new(d);
            link.max_reply.set(Some(n));
            let failed = match d.family {
                Family::WalkPlay => block_on(wp::Session::new(d, &link).read()).is_err(),
                Family::Fiio => block_on(fiio::Session::new(d, &link).read()).is_err(),
                Family::MoondropGen1 => true, // never reads
            };
            assert!(failed, "{} with {n}-byte replies", d.id);
        }
    }
}

#[test]
fn non_numeric_imported_values_are_flagged_and_not_sent() {
    let p = parse_json_eq(r#"{"filters":[{"type":"PK","freq":1000,"gain":"abc","q":"abc"}]}"#).unwrap();
    let mut prof = Profile::new("Bad import");
    prof.bands = p.bands;
    for d in devices() {
        assert!(!kurva_core::devices::profile_issues(d, &prof).is_empty(), "{} shows no issue", d.id);
        if d.family == Family::Fiio {
            assert!(fiio::plan(d, &prof, d.slots.user.first().copied().unwrap_or(0)).is_err(), "{} plans a NaN band", d.id);
        }
    }
}
