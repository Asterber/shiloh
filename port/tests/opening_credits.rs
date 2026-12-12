//! H2420: fo-107 (no response to Cook) arms the first 3000 ms card 4500 ms after RollHdCredits.
use std::path::PathBuf;
use xf::front::{self, host, Session};
use xf::hdb::Hdb;
use xf::save::{self, SaveState};

fn data() -> Option<(PathBuf, Hdb, Hdb)> {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/InstalledGame");
    if !d.join("XFiles.hdb").exists() { return None; }
    let h = Hdb::open(d.join("XFiles.hdb")).unwrap();
    let g = Hdb::open(d.join("XFiles.gam")).unwrap();
    Some((d, h, g))
}

#[test]
fn cook_reply_starts_nonblocking_titles() {
    let Some((d, h, g)) = data() else { return };
    for enabled in [false, true] {
        let mut rules = front::rules_hyp();
        rules.h2420_opening_credits = enabled;
        let mut s = Session::with_rules(&h, &g, &d, rules);
        s.r.new_game();
        front::settle(&mut s, 100, 60_000);
        assert!(s.r.w.opening_credits.is_none());
        assert_eq!(s.click_at(220, 370).unwrap().owner, 0x46fc);
        s.tick(0);
        if !enabled {
            assert!(s.r.w.opening_credits.is_none());
            continue;
        }
        let roll = s.r.w.opening_credits.unwrap();
        assert_eq!(roll.visible(roll.at + 4499), None);
        assert_eq!(roll.visible(roll.at + 4500), Some(4));
        assert_eq!(roll.visible(roll.at + 7499), Some(4));
        assert_eq!(roll.visible(roll.at + 7500), None);
        assert_eq!(roll.visible(roll.at + 9000), Some(5));
        assert_eq!(roll.visible(roll.at + 24 * 4500), Some(27));
        assert_eq!(roll.current(roll.at + 25 * 4500), None);
        for _ in 0..45 { s.tick(100); }
        assert_eq!(s.r.w.opening_credits, Some(roll));
        let with = s.render();
        let st = s.r.save_state(&SaveState::from_gam(&g));
        let saved = Hdb::from_bytes(save::build(&g, &st).unwrap().0);
        let mut loaded = Session::with_rules(&h, &saved, &d, front::rules_hyp());
        loaded.load_game();
        assert_eq!(loaded.r.w.opening_credits.unwrap().visible(4500), Some(4));
        host::alt(&mut s, 0x4a, true);
        assert_eq!(s.r.w.opening_credits, None);
        let without = s.render();
        if s.lib.find("XFilesC.dll").is_some() && s.lib.find("Hcd.ttr").is_some() {
            let changed: Vec<_> = with.chunks_exact(3).zip(without.chunks_exact(3)).enumerate()
                .filter(|(_, (a,b))| a != b).map(|(i,_)| (i % 640, i / 640)).collect();
            assert!(changed.len() > 100);
            assert!(changed.iter().all(|&(x,y)| (120..520).contains(&x) && (260..325).contains(&y)));
        }
    }
}

#[test]
fn silence_starts_titles_even_without_a_click() {
    let Some((d, h, g)) = data() else { return };
    let mut s = Session::with_rules(&h, &g, &d, front::rules_hyp());
    s.r.new_game();
    s.r.w.vars.set_native(0x3e2, Some(1), 2);
    while s.now < 70_000 && s.r.w.opening_credits.is_none() { s.tick(100); }
    let roll = s.r.w.opening_credits.unwrap();
    assert_eq!(roll.visible(roll.at + 4500), Some(1));
    front::settle(&mut s, 100, 30_000);
    assert_eq!(s.r.w.opening_credits, Some(roll));
    assert!(s.click_at(320, 210).is_some());
}
