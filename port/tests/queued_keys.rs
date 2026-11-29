//! H2420: queued key presses keep their own key. `XF_EN_DIR` = the user's own EN DVD image or its files; skipped without it.
use xf::front::{host, settle, settle_timers, Session};
use xf::hdb::Hdb;
use xf::world::devices::MenuChoice;
use xf::world::Rules;

/// The save screen's first slot text after `keys` (virtual-key codes), all delivered before the queue runs.
fn typed(rules: Rules, keys: &[u32]) -> Option<String> {
    xf::vfs::install();
    let mut src = xf::vfs::env_sources("XF_EN_DIR");
    if src.len() == 1 && src[0].is_dir() && !src[0].join("XFiles.hdb").exists() {
        src = xf::media::lang::layers(&src[0]);
    }
    if src.is_empty() {
        eprintln!("skipping: XF_EN_DIR not set");
        return None;
    }
    let root = xf::vfs::data_root(&src, &mut |_| {}).expect("the EN data set");
    let h = Hdb::open(root.join("XFiles.hdb")).unwrap();
    let g = Hdb::open(root.join("XFiles.gam")).unwrap();
    let mut s = Session::with_rules(&h, &g, &root, rules);
    s.r.new_game();
    settle_timers(&mut s, 100, 900_000);
    s.r.open_menu();
    s.menu_choose(MenuChoice::Save);
    settle(&mut s, 100, 60_000);
    for &k in keys {
        host::key(&mut s, k);
    }
    settle(&mut s, 100, 60_000);
    Some(s.r.w.save_slot_text(0).to_string())
}

#[test]
fn h2420_each_key_event_keeps_its_key() {
    let on = Rules::all();
    let off = Rules { h2420_queued_keys: false, ..Rules::all() };
    let Some(t) = typed(on, &[0xbd]) else { return };
    assert_eq!(t, "-");
    assert_eq!(typed(on, &[0x41, 0xbd, 0x42]).unwrap(), "A-B");
    assert_eq!(typed(on, &[0x41, 0x42, 0x43]).unwrap(), "ABC");
    assert_eq!(typed(off, &[0xbd]).unwrap(), "--", "the old behaviour");
    assert_eq!(typed(off, &[0x41, 0x42, 0x43]).unwrap(), "CCC", "the old behaviour");
}
