use super::edit::DEPTH;
use super::plan::Instrument;
use super::*;

fn wav(song: &Song) -> Vec<u8> {
    let mut data = Vec::new();
    Plan::compile(song)
        .export(|b| {
            data.extend_from_slice(b);
            Ok(())
        })
        .unwrap();
    data
}
#[test]
fn after_hours_matches_the_flat_score() {
    let mut bytes = Vec::new();
    let score = score::Score::load(include_bytes!("../../examples/after-hours.od")).unwrap();
    score::render(&score, |b| {
        bytes.extend_from_slice(b);
        Ok(())
    })
    .unwrap();
    assert!(wav(&Song::initial(true)) == bytes);
}

#[test]
fn glass_current_is_editable_and_playable_from_each_bar() {
    let project = include_bytes!("../../examples/glass-current.odaw");
    let song = Song::decode(project).unwrap();
    assert_eq!((song.count, song.bars, song.bpm), (6, 8, 142));
    let mut saved = [0; Song::SIZE];
    assert_eq!(song.encode(&mut saved), project);

    // These pad chords share a pattern. A single placement can still be forked.
    assert_eq!(song.clips[1][0], song.clips[1][4]);
    let variant = song.variation(1, 4).unwrap().preview(&song).unwrap();
    assert_ne!(variant.clips[1][0], variant.clips[1][4]);
    let plan = Plan::compile(&song);
    let forked = Plan::compile(&variant);
    let mut transport = Transport::default();
    for bar in 0..song.bars as usize {
        let mut live = [[0.; 2]; 384];
        let mut offline = [[0.; 2]; 384];
        transport.position(&plan, None, Some(bar));
        transport.render(&plan, &mut live);
        forked.mix(plan.bar(bar), &mut offline);
        assert!(live == offline);
        assert!(live.iter().flatten().any(|s| s.abs() > 0.01));
    }
}

#[test]
fn export_keeps_the_last_bar_even_if_all_voices_end_early() {
    let song = Edit::one(Op::Bars(2)).preview(&Song::initial(true)).unwrap();
    let plan = Plan::compile(&song);
    assert!(plan.release > plan.bar(1) && plan.release < plan.end);
    let exported = wav(&song);
    assert_eq!(exported.len(), 58 + plan.end as usize * 8);
    assert!(exported[58 + plan.release as usize * 8..].iter().all(|&b| b == 0));
}

#[test]
fn linked_edits_forks_undo_and_branch() {
    let mut h = History::new();
    let mut s = Song::initial(true);
    let first = s;
    let dup = s.duplicate(0).unwrap();
    h.commit(&mut s, dup).unwrap();
    let linked = s;
    let fork = s.variation(0, 1).unwrap();
    let draft = fork.preview(&s).unwrap();
    h.commit(&mut s, fork).unwrap();
    assert!(s == draft);
    assert_ne!(s.clips[0][0], s.clips[0][1]);
    assert!(wav(&s) == wav(&linked));
    h.commit(&mut s, Edit::one(Op::Note(1, 0, Hit::default()))).unwrap();
    let changed = s;
    assert!(s.patterns[0] == first.patterns[0]);
    assert!(wav(&s) != wav(&linked));
    for expected in [&draft, &linked, &first] {
        assert!(h.undo(&mut s));
        assert!(&s == expected);
    }
    for expected in [&linked, &draft, &changed] {
        assert!(h.redo(&mut s));
        assert!(&s == expected);
    }
    assert!(!h.redo(&mut s));
    h.undo(&mut s);
    assert!(h.commit(&mut s, Edit::one(Op::Bpm(0))).is_err());
    assert!(s == draft);
    assert!(h.redo(&mut s));
    h.undo(&mut s);
    h.commit(&mut s, Edit::one(Op::Bpm(140))).unwrap();
    assert!(!h.redo(&mut s));
}
#[test]
fn reverse_composition_and_history_limit() {
    let mut h = History::new();
    let mut s = Song::initial(false);
    let mut e = Edit::one(Op::Bpm(150));
    e.push(Op::Bpm(135));
    let mut t = s.tracks[2];
    t.mute = true;
    e.push(Op::Track(2, t));
    e.push(Op::Count(6));
    h.commit(&mut s, e).unwrap();
    assert_eq!(s.bpm, 135);
    h.undo(&mut s);
    assert!(s == Song::initial(false));
    for bpm in 60..210 {
        h.commit(&mut s, Edit::one(Op::Bpm(bpm))).unwrap();
    }
    for _ in 0..DEPTH {
        assert!(h.undo(&mut s));
    }
    assert!(!h.undo(&mut s));
    assert_eq!(s.bpm, 209 - DEPTH as u16);
}
#[test]
fn file_and_seek_keep_links_rests_and_release() {
    let mut s = Song::initial(true);
    s.tracks[0].sound.decay = 100;
    s.tracks[1].mute = true;
    s.tracks[0].layer.level = 44;
    s.tracks[0].interval = -12;
    s.tracks[0].solo = true;
    s.bpm = 237;
    s = s.duplicate(0).unwrap().preview(&s).unwrap();
    let mut buf = [0; Song::SIZE];
    let len = s.encode(&mut buf).len();
    let copy = Song::decode(&buf[..len]).unwrap();
    assert!(s == copy);
    buf[6] = 0;
    assert!(Song::decode(&buf[..len]).is_err());
    let plan = Plan::compile(&copy);
    assert!(plan.release > plan.end);
    let mut audio = vec![[0.; 2]; plan.release as usize];
    plan.mix(0, &mut audio);
    for at in [1337, plan.bar(1) - 30, plan.end + 357] {
        let mut span = [[0.; 2]; 777];
        plan.mix(at, &mut span);
        assert_eq!(span, &audio[at as usize..at as usize + 777]);
    }
}
#[test]
fn cross_track_move_overwrite_and_chord_edits_are_invertible() {
    let mut h = History::new();
    let mut song = Song::initial(true);
    let original = song;
    let link = song.move_clip((0, 0), (1, 3), true).unwrap();
    h.commit(&mut song, link).unwrap();
    assert_eq!(song.bars, 4);
    assert_eq!(song.clips[1][3], song.clips[0][0]);
    let edit = song.velocity(0, 0, 72).unwrap();
    h.commit(&mut song, edit).unwrap();
    assert!(song.patterns[0][..2].iter().all(|n| n.velocity == 72));
    let moved = song.move_clip((1, 3), (3, 0), false).unwrap();
    h.commit(&mut song, moved).unwrap();
    assert_eq!(song.clips[1][3], EMPTY);
    assert_eq!(song.clips[3][0], 0);
    let clear = song.clear(0);
    h.commit(&mut song, clear).unwrap();
    assert!(song.patterns[0].iter().all(|n| n.len == 0));
    h.undo(&mut song);
    h.undo(&mut song);
    let shorten = song.remove_last_bar();
    h.commit(&mut song, shorten).unwrap();
    assert_eq!(song.clips[1][3], EMPTY);
    h.undo(&mut song);
    assert_eq!(song.clips[1][3], 0);
    h.undo(&mut song);
    h.undo(&mut song);
    assert!(song == original);
}

#[test]
fn layer_changes_audio_and_undo_restores_it() {
    let mut h = History::new();
    let mut s = Song::initial(true);
    let dry = wav(&s);
    let mut track = s.tracks[0];
    track.layer.level = 32;
    track.interval = 7;
    h.commit(&mut s, Edit::one(Op::Track(0, track))).unwrap();
    let wet = wav(&s);
    assert!(wet != dry);
    h.undo(&mut s);
    assert!(wav(&s) == dry);
    h.redo(&mut s);
    assert!(wav(&s) == wet);
}

#[test]
fn loop_bar_excludes_neighbors_and_carries_the_release() {
    let mut s = Song::initial(true);
    let single = Plan::compile(&s);
    s = s.duplicate(0).unwrap().preview(&s).unwrap();
    let pair = Plan::compile(&s);
    let mut tr = Transport::default();
    tr.position(&pair, Some((0, 1)), None);
    let mut audio = vec![[0.; 2]; single.end as usize + 2048];
    for chunk in audio.chunks_mut(391) {
        tr.render(&pair, chunk);
    }
    let mut reference = vec![[0.; 2]; audio.len()];
    single.mix(0, &mut reference);
    single.mix(0, &mut reference[single.end as usize..]);
    let error =
        audio.iter().flatten().zip(reference.iter().flatten()).map(|(x, y)| (x - y).abs()).fold(0., f64::max);
    assert!(error == 0., "Max error {error}");
    tr.position(&pair, None, Some(1));
    assert_eq!(tr.cursor, pair.bar(1));
    s.bpm = 128;
    let faster = Plan::compile(&s);
    tr.swap_plan(&pair, &faster);
    assert_eq!(tr.cursor, faster.bar(1));
}

#[test]
fn chord_inversions_are_atomic_and_reject_collisions() {
    let mut song = Song::initial(false);
    let mut history = History::new();
    let root = Hit { step: 3, len: 4, key: 60, velocity: 80, ..Hit::default() };
    let notes = voicing(root, 4, 1).unwrap();
    assert_eq!(notes.map(|n| n.key), [72, 63, 67, 70]);
    let chord = song.stamp(0, notes).unwrap();
    history.commit(&mut song, chord).unwrap();
    let duplicate = song.stamp(0, notes).unwrap();
    assert!(history.commit(&mut song, duplicate).is_err());
    assert_eq!(&song.patterns[0][..4], &notes);
    assert!(history.undo(&mut song));
    assert!(song.patterns[0].iter().all(|n| n.len == 0));
    assert!(history.redo(&mut song));
    assert_eq!(&song.patterns[0][..4], &notes);
    assert!(voicing(Hit { key: 124, ..root }, 1, 0).is_err());
}

#[test]
fn expression_survives_projects_seeking_and_different_buffers() {
    let mut s = Song::initial(true);
    s.tracks[1].sub = 80;
    s.tracks[1].duck = 3;
    s.patterns[BANK][0].slide = -5;
    s.patterns[4 * BANK][0].repeats = 2;
    let mut data = [0; Song::SIZE];
    let encoded = s.encode(&mut data);
    assert_eq!(encoded[4], 2);
    let loaded = Song::decode(encoded).unwrap();
    assert!(loaded == s);
    assert!(Song::decode(&encoded[..encoded.len() - 1]).is_err());
    let len = encoded.len();
    data[len - 1] = 8;
    assert!(Song::decode(&data[..len]).is_err());
    let plan = Plan::compile(&loaded);
    let mut full = vec![[0.; 2]; plan.release.max(plan.end) as usize];
    plan.mix(0, &mut full);
    let mut blocks = vec![[0.; 2]; full.len()];
    for (i, dst) in blocks.chunks_mut(257).enumerate() {
        plan.mix((i * 257) as u32, dst);
    }
    assert!(blocks == full);
    // A seek into a slide includes any active trigger envelope and releases.
    for pos in [99, 2197, 10951, 14233] {
        let mut span = [[0.; 2]; 384];
        plan.mix(pos as u32, &mut span);
        assert_eq!(span, full[pos..pos + span.len()]);
    }
}

#[test]
fn kick_ducks_centered_sub_then_releases_and_mute_removes_the_trigger() {
    let mut s = Song::initial(false);
    s.tracks[1].sound.pan = 100;
    s.tracks[1].sub = 100;
    s.patterns[BANK][0] = Hit { step: 0, len: 16, key: 36, velocity: 124, ..Hit::default() };
    s.patterns[2 * BANK][0] = Hit { step: 0, len: 1, key: 36, velocity: 127, ..Hit::default() };
    // Ducking uses onset events and is independent of the kick fader.
    s.tracks[2].sound.level = 0;
    let render = |s: &Song| {
        let mut signal = vec![[0.; 2]; 8500];
        Plan::compile(s).mix(0, &mut signal);
        signal
    };
    let dry = render(&s);
    assert!(dry.iter().all(|f| f[0] == f[1]));
    s.tracks[1].duck = 3;
    let wet = render(&s);
    assert!(dry[96][0].abs() > 0.01);
    assert!(wet[96][0].abs() < dry[96][0].abs() * 0.25);
    assert_eq!(&dry[7000..], &wet[7000..]);
    s.tracks[2].mute = true;
    assert!(render(&s) == dry);
}

#[test]
fn multi_bar_loop_matches_a_repeated_arrangement_including_ducked_tails() {
    let mut s = Song::initial(false);
    s.bpm = 120;
    s.bars = 5;
    // Only bars 2 and 3 belong to the loop. Their neighbors are deliberately loud.
    s.patterns[0][0] = Hit { key: 70, len: 16, velocity: 120, ..Hit::default() };
    s.clips[0][3] = 0;
    s.patterns[BANK][0] = Hit { key: 36, len: 16, velocity: 98, slide: 5, ..Hit::default() };
    s.patterns[2 * BANK][0] = Hit { key: 36, len: 1, velocity: 110, ..Hit::default() };
    s.tracks[1].sub = 75;
    s.tracks[1].duck = 3;
    s.clips[1][2] = BANK as u8;
    s.clips[2][1] = (2 * BANK) as u8;
    let plan = Plan::compile(&s);
    let mut transport = Transport::default();
    transport.position(&plan, Some((1, 3)), None);
    let mut live = vec![[0.; 2]; (plan.bar(2) + 4000) as usize];
    for slice in live.chunks_mut(389) {
        transport.render(&plan, slice);
    }
    assert_eq!(transport.cursor, plan.bar(1) + 4000);
    let mut expanded = s;
    for t in 0..s.count as usize {
        for bar in 0..4 {
            expanded.clips[t][bar] = s.clips[t][1 + bar % 2];
        }
    }
    let mut reference = vec![[0.; 2]; live.len()];
    Plan::compile(&expanded).mix(0, &mut reference);
    let peak =
        live.iter().flatten().zip(reference.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
    assert!(peak < 1e-12, "loop seam error {peak}");
}

#[test]
fn slide_reaches_its_destination_and_triplets_land_on_fractional_steps() {
    let mut s = Song::initial(false);
    let root = Hit { step: 0, len: 4, key: 45, velocity: 90, ..Hit::default() };
    s.tracks[1].sub = 100;
    s.tracks[1].sound.tone = 0;
    s.bpm = 120;
    let bass = Instrument::new(s.tracks[1]);
    let sustain = |h| {
        let mut audio = vec![[0.; 2]; 30000];
        bass.mix(&mut audio, 0, 24000, h);
        audio
    };
    let dry = sustain(root);
    let bent = sustain(Hit { slide: 12, ..root });
    assert!(dry[..12000] == bent[..12000]);
    let cycles = |frames: &[[f64; 2]]| frames.windows(2).filter(|p| p[0][0] < 0. && p[1][0] >= 0.).count();
    // Count 100 ms of the release starting 1 ms past the phase boundary.
    assert_eq!(cycles(&dry[24048..28848]), 11);
    assert_eq!(cycles(&bent[24048..28848]), 22);

    let mut rolled = vec![[0.; 2]; 6000];
    let mut first = vec![[0.; 2]; 6000];
    let hats = Instrument::new(s.tracks[4]);
    let roll = Hit { key: 84, len: 1, repeats: 2, ..root };
    hats.mix(&mut rolled, 0, 6000, roll);
    hats.mix(&mut first, 0, 2000, Hit { repeats: 0, ..roll });
    let energy = |a: &[[f64; 2]]| a.iter().map(|s| s[0] * s[0]).sum::<f64>();
    for onset in [2000, 4000] {
        assert!(energy(&rolled[onset + 80..onset + 380]) > energy(&rolled[onset - 300..onset]));
    }
    assert!(energy(&rolled[4000..]) > energy(&first[4000..]));
}

#[test]
fn sparse_instruments_survive_undo_playback_and_file_versions() {
    let mut song = Song::initial(false);
    let mut history = History::new();
    let slot = TRACKS - 1;
    let slot_edit = song.instrument(slot, 3, 0).unwrap();
    history.commit(&mut song, slot_edit).unwrap();
    assert_eq!(song.count, 18);
    assert!((5..slot).all(|i| !song.active(i)));
    assert_eq!(song.tracks[slot].sound.track, 17);
    assert_eq!(song.clips[slot][0], (slot * BANK) as u8);
    assert!(history.undo(&mut song));
    assert_eq!(song.count, 5);
    assert!(!song.active(slot));
    assert!(history.redo(&mut song));
    let hit = Hit { key: 38, velocity: 101, len: 6, slide: -3, ..Hit::default() };
    history.commit(&mut song, Edit::one(Op::Note(slot * BANK, 0, hit))).unwrap();
    let mut before = [[0.; 2]; 384];
    Plan::compile(&song).mix(0, &mut before);
    assert!(before.iter().flatten().any(|s| s.abs() > 0.01));
    let patch = song.instrument(slot, 2, 0).unwrap();
    history.commit(&mut song, patch).unwrap();
    assert_eq!(song.patterns[slot * BANK][0], hit);
    let mut after = [[0.; 2]; 384];
    Plan::compile(&song).mix(0, &mut after);
    assert_ne!(after, before);
    assert!(history.undo(&mut song));
    let mut data = [0; Song::SIZE];
    assert_eq!(song.encode(&mut data)[4], 3);
    let loaded = Song::decode(&data).unwrap();
    assert!(song == loaded);
    let mut reopened = [[0.; 2]; 384];
    Plan::compile(&loaded).mix(0, &mut reopened);
    assert_eq!(before, reopened);
    let middle = song.instrument(9, 4, 0).unwrap();
    history.commit(&mut song, middle).unwrap();
    assert!(song.active(9) && song.active(slot) && !song.active(8));
    let invalid = song.move_clip((slot, 0), (8, 0), true).unwrap();
    assert!(history.commit(&mut song, invalid).is_err());
    assert!(song.instrument(TRACKS, 1, 0).is_err());
    assert!(song.instrument(1, 99, 0).is_err());
}

#[test]
fn original_eight_slot_projects_keep_their_bytes() {
    let mut data = [0; Song::SIZE];
    for original in [
        include_bytes!("../../examples/glass-current.odaw").as_slice(),
        include_bytes!("../../examples/glass-current-live.odaw").as_slice(),
    ] {
        let song = Song::decode(original).unwrap();
        assert!(song.encode(&mut data) == original);
        data[7] = 9;
        assert!(Song::decode(&data[..original.len()]).is_err());
    }
}

#[cfg(any(strings, alloy))]
#[test]
fn shared_amp_matches_chord_preview_and_survives_seeks() {
    let mut s = Song::initial(false);
    s.bpm = 120;
    let t = &mut s.tracks[0];
    t.sound.x = 466;
    t.sound.y = 168;
    t.sound.tone = 80;
    t.sound.decay = 28;
    let mut notes = [Hit::default(); 4];
    for (i, key) in [38, 45, 50].into_iter().enumerate() {
        notes[i] = Hit { key, len: 2, velocity: 115, repeats: 1, slide: 4, ..Hit::default() };
        s.patterns[0][i] = notes[i];
    }
    let plan = Plan::compile(&s);
    let mut whole = vec![[0.; 2]; plan.release as usize + 10];
    plan.mix(0, &mut whole);
    let mut preview = vec![[0.; 2]; whole.len()];
    let voice = Instrument::new(s.tracks[0]);
    for (i, chunk) in preview.chunks_mut(137).enumerate() {
        voice.preview(&notes, (137 * i) as u32, 12000, chunk);
    }
    assert!(whole == preview);
    assert!(whole[plan.release as usize..].iter().flatten().all(|&v| v == 0.));
    for at in [0, 1, 7, 18, 19, 384, 5997, 12001, plan.release as usize - 150] {
        let mut piece = [[0.; 2]; 128];
        plan.mix(at as u32, &mut piece);
        assert!(whole[at..at + 128] == piece, "seek at {at}");
    }
    // A shared nonlinear stage must interact across notes.
    let mut separate = [[0.; 2]; 1024];
    for &note in &notes[..3] {
        let mut single = [Hit::default(); 4];
        single[0] = note;
        voice.preview(&single, 0, 12000, &mut separate);
    }
    assert!(whole.iter().flatten().zip(separate.iter().flatten()).any(|(a, b)| (a - b).abs() > 0.02));
}

#[cfg(any(strings, alloy))]
#[test]
fn ringing_chords_share_the_amp_across_a_loop() {
    let mut s = Song::initial(false);
    s.bpm = 120;
    s.tracks[0].sound.x = 475;
    s.tracks[0].sound.y = 210;
    s.tracks[0].duck = 3;
    s.patterns[2 * BANK][0] = Hit { key: 36, len: 1, velocity: 102, ..Hit::default() };
    for (i, (key, step)) in [(38, 0), (45, 0), (42, 15), (49, 15)].into_iter().enumerate() {
        s.patterns[0][i] = Hit { key, len: 1, step, velocity: 96, ..Hit::default() };
    }
    let single = Plan::compile(&s);
    let double = Plan::compile(&s.duplicate(0).unwrap().preview(&s).unwrap());
    let mut tr = Transport::default();
    tr.cursor = single.end - 37;
    let mut live = [[0.; 2]; 2048];
    let mut repeated = [[0.; 2]; 2048];
    double.mix(tr.cursor, &mut repeated);
    for part in live.chunks_mut(97) {
        tr.render(&single, part);
    }
    let err =
        live.iter().flatten().zip(repeated.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
    assert!(err < 1e-12, "loop error {err}");
}
