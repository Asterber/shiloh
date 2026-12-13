//! Game data from disc images (port feature, `xf::vfs` over `xf::iso`): synthetic images built in code (tiny made-up
//! files, no game bytes), merged with folders; plus an ignored check against the user's own images when present.
use std::path::{Path, PathBuf};
use xf::iso::build::image;
use xf::vfs::DataSet;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xf-discs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Disc 1: an install folder (MININST) with the database files, the first disc's movies at the root.
fn disc1() -> Vec<u8> {
    image(
        "XFILES1",
        &[
            ("MININST/XFiles.hdb", b"hdb-1"),
            ("MININST/XFiles.gam", b"gam-1"),
            ("MININST/XT/100.xtx", b"text"),
            ("MININST/XV/1.xmv", b"movie-1-mini"),
            ("XV/1.xmv", b"movie-1-root"),
            ("XV/1.HOT", b"HSPT"),
            ("NAV1.NMV", b"nav-1"),
            ("SETUP.EXE", b"MZ"),
        ],
        true,
        2048,
    )
}

/// Disc 2: movies only, raw 2352-byte sectors, no Joliet (upper-case 8.3 names).
fn disc2() -> Vec<u8> {
    image("XFILES2", &[("XV/2.xmv", b"movie-2"), ("XN/3.xmv", b"loop-3"), ("NAV2.NMV", b"nav-2")], false, 2352)
}

#[test]
fn discs_merge_in_layers() {
    let d = tmp("merge");
    // given in the "wrong" order: the volume labels order the discs
    std::fs::write(d.join("b.iso"), disc2()).unwrap();
    std::fs::write(d.join("a.bin"), disc1()).unwrap();
    let ds = DataSet::open(&[d.join("b.iso"), d.join("a.bin")]).unwrap();
    assert_eq!(ds.root, d.join("b.iso"));
    assert_eq!(ds.images.len(), 2);
    let layers = ds.describe();
    assert!(layers[0].ends_with("[XFILES1]/MININST"), "{layers:?}");
    assert!(layers[1].ends_with("[XFILES1]/"), "{layers:?}");
    assert!(layers[2].ends_with("[XFILES2]/"), "{layers:?}");
    // case-insensitive names; MININST first
    assert_eq!(ds.read(Path::new("xfiles.HDB")).unwrap(), b"hdb-1");
    assert_eq!(ds.read(Path::new("XV/1.XMV")).unwrap(), b"movie-1-mini");
    assert_eq!(ds.read(Path::new("xv/2.xmv")).unwrap(), b"movie-2");
    assert_eq!(ds.read(Path::new("nav2.nmv")).unwrap(), b"nav-2");
    assert_eq!(ds.size(Path::new("XN/3.XMV")).unwrap(), 6);
    let mut b = [0u8; 4];
    assert_eq!(ds.read_at(Path::new("XN/3.xmv"), 2, &mut b).unwrap(), 4);
    assert_eq!(&b, b"op-3");
    // the union of the layers; the install folder is not a sub-folder of the game folder
    let mut top: Vec<String> = ds.read_dir(Path::new("")).unwrap().into_iter().map(|e| e.name.to_lowercase()).collect();
    top.sort();
    assert_eq!(top, ["nav1.nmv", "nav2.nmv", "setup.exe", "xfiles.gam", "xfiles.hdb", "xn", "xt", "xv"]);
    let mut xv: Vec<String> =
        ds.read_dir(Path::new("XV")).unwrap().into_iter().map(|e| e.name.to_lowercase()).collect();
    xv.sort();
    assert_eq!(xv, ["1.hot", "1.xmv", "2.xmv"]);
    assert!(ds.read(Path::new("../a.bin")).is_err() && ds.read(Path::new("nope")).is_err());
    assert!(ds.is_dir(Path::new("xt")) && !ds.is_file(Path::new("xt")));
    assert!(ds.check().iter().all(|(fatal, _)| !fatal), "{:?}", ds.check());
    let _ = std::fs::remove_dir_all(&d);
}

/// An installed folder given first wins over the discs; the discs fill in what it lacks.
#[test]
fn installed_folder_first() {
    let d = tmp("installed");
    let inst = d.join("game");
    std::fs::create_dir_all(inst.join("XV")).unwrap();
    std::fs::write(inst.join("XFiles.hdb"), b"hdb-installed").unwrap();
    std::fs::write(inst.join("XV/1.xmv"), b"movie-1-installed").unwrap();
    std::fs::write(d.join("cd1.iso"), disc1()).unwrap();
    let ds = DataSet::open(&[inst.clone(), d.join("cd1.iso")]).unwrap();
    assert_eq!(ds.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-installed");
    assert_eq!(ds.read(Path::new("XV/1.xmv")).unwrap(), b"movie-1-installed");
    assert_eq!(ds.read(Path::new("XFiles.gam")).unwrap(), b"gam-1");
    assert_eq!(ds.read(Path::new("xt/100.XTX")).unwrap(), b"text");
    let _ = std::fs::remove_dir_all(&d);
}

/// A folder of images: every image in it (a `.bin` that is no ISO 9660 image is skipped); `needs_vfs` decides when
/// the merged view is used at all.
#[test]
fn folder_of_images() {
    let d = tmp("folder");
    std::fs::write(d.join("x2.iso"), disc2()).unwrap();
    std::fs::write(d.join("x1.ISO"), disc1()).unwrap();
    std::fs::write(d.join("other.bin"), b"not a disc image").unwrap();
    assert!(xf::vfs::needs_vfs(&[d.clone()]));
    let ds = DataSet::open(&[d.clone()]).unwrap();
    assert_eq!(ds.images.len(), 2);
    assert_eq!(ds.read(Path::new("XV/2.XMV")).unwrap(), b"movie-2");
    // an installed folder alone is read as before (no merged view)
    let inst = d.join("inst");
    std::fs::create_dir_all(&inst).unwrap();
    std::fs::write(inst.join("XFiles.hdb"), b"h").unwrap();
    assert!(!xf::vfs::needs_vfs(&[inst.clone()]));
    assert!(xf::vfs::needs_vfs(&[inst, d.join("x1.ISO")]));
    // an empty folder is an error
    let empty = d.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(DataSet::open(&[empty]).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// A folder of disc folders (the German CD set as `X-Files-DE/disk1/*.iso … disk7/*.iso`): the images one level down;
/// a folder with neither game files nor images (here or below) says so.
#[test]
fn folder_of_disc_folders() {
    let d = tmp("subfolders");
    for (sub, name, img) in [("disk1", "cd 1.iso", disc1()), ("disk2", "cd 2.iso", disc2())] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
        std::fs::write(d.join(sub).join(name), img).unwrap();
    }
    assert!(xf::vfs::needs_vfs(&[d.clone()]));
    let ds = DataSet::open(&[d.clone()]).unwrap();
    assert_eq!(ds.images.len(), 2);
    assert_eq!(ds.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-1");
    assert_eq!(ds.read(Path::new("XV/2.XMV")).unwrap(), b"movie-2");
    let none = d.join("none");
    std::fs::create_dir_all(none.join("sub")).unwrap();
    std::fs::write(none.join("sub/readme.txt"), b"x").unwrap();
    assert!(xf::vfs::needs_vfs(&[none.clone()]));
    let e = xf::vfs::data_root(&[none.clone()], &mut |_| {}).unwrap_err();
    assert!(e.contains("no game files (XFiles.hdb) and no disc images") && e.contains("sub-folders"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A disc with two languages (the EN DVD's `English/` and `Francais/`, each with MININST): the English one only.
#[test]
fn one_language_per_disc() {
    let d = tmp("lang");
    let img = image(
        "XFILES1",
        &[
            ("Francais/MININST/XFiles.hdb", b"hdb-fr"),
            ("Francais/XV/1.xmv", b"fr"),
            ("English/MININST/XFiles.hdb", b"hdb-en"),
            ("English/MININST/XFiles.gam", b"gam-en"),
            ("English/MEDINST/XV/2.xmv", b"en-2"),
            ("English/XV/1.xmv", b"en"),
        ],
        true,
        2048,
    );
    std::fs::write(d.join("dvd.mdf"), img).unwrap();
    let ds = DataSet::open(&[d.join("dvd.mdf")]).unwrap();
    assert_eq!(ds.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-en");
    assert_eq!(ds.read(Path::new("XV/1.xmv")).unwrap(), b"en");
    assert_eq!(ds.read(Path::new("XV/2.xmv")).unwrap(), b"en-2");
    assert_eq!(ds.skipped.len(), 1);
    assert!(ds.skipped[0].ends_with("Francais"));
    // H2371 / H2372: the French folder asked for by language; the folder left out named by its language
    assert_eq!(ds.skipped_langs(), vec!["fr"]);
    let fr = DataSet::open_lang(&[d.join("dvd.mdf")], Some("fr")).unwrap();
    assert_eq!(fr.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-fr");
    assert_eq!(fr.read(Path::new("XV/1.xmv")).unwrap(), b"fr");
    assert_eq!(fr.skipped_langs(), vec!["en"]);
    // a language the disc lacks: the English folder, as without one
    let de = DataSet::open_lang(&[d.join("dvd.mdf")], Some("de")).unwrap();
    assert_eq!(de.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-en");
    let _ = std::fs::remove_dir_all(&d);
}

/// H2370: a disc's language folder copied (or mounted) alone — `--data …/Francais` — holds the database only in its
/// MININST: its install folders are layered (MININST, MEDINST, the folder), not the folder read as an installed game.
#[test]
fn language_folder_alone() {
    let d = tmp("frdir");
    let fr = d.join("Francais");
    for (p, b) in [
        ("LAYOUT.BIN", "installer metadata, not a disc image"),
        ("MININST/XFILES.HDB", "hdb-fr"),
        ("MININST/XFILES.GAM", "gam-fr"),
        ("MININST/XV/1.XMV", "mini"),
        ("MEDINST/NAVM.NMV", "navm"),
        ("MEDINST/XV/2.XMV", "med"),
        ("XV/1.XMV", "root-1"),
        ("XV/3.XMV", "root-3"),
        ("X7.PFF", "x7"),
        ("NAV1.NMV", "nav-1"),
    ] {
        std::fs::create_dir_all(fr.join(p).parent().unwrap()).unwrap();
        std::fs::write(fr.join(p), b).unwrap();
    }
    assert!(xf::vfs::needs_vfs(std::slice::from_ref(&fr)));
    let ds = DataSet::open(std::slice::from_ref(&fr)).unwrap();
    assert_eq!(ds.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-fr");
    assert_eq!(ds.read(Path::new("xv/1.xmv")).unwrap(), b"mini");
    assert_eq!(ds.read(Path::new("xv/2.xmv")).unwrap(), b"med");
    assert_eq!(ds.read(Path::new("xv/3.xmv")).unwrap(), b"root-3");
    assert_eq!(ds.read(Path::new("NAVM.NMV")).unwrap(), b"navm");
    assert!(ds.check().iter().all(|(fatal, _)| !fatal), "{:?}", ds.check());
    // the three folders given one by one (the workaround of issue #3): the same files
    let ds3 = DataSet::open(&[fr.join("MININST"), fr.join("MEDINST"), fr.clone()]).unwrap();
    assert_eq!(ds3.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-fr");
    assert_eq!(ds3.read(Path::new("xv/2.xmv")).unwrap(), b"med");
    // an installed game is still read as it is
    let inst = d.join("inst");
    std::fs::create_dir_all(inst.join("XV")).unwrap();
    std::fs::write(inst.join("XFiles.hdb"), b"h").unwrap();
    std::fs::write(inst.join("XV/1.xmv"), b"m").unwrap();
    assert!(!xf::vfs::needs_vfs(std::slice::from_ref(&inst)));
    let _ = std::fs::remove_dir_all(&d);
}

/// Without the database on the discs (only an installer archive): a fatal problem that says what to do.
#[test]
fn missing_database_is_reported() {
    let d = tmp("cab");
    let cab = vec![7u8; 10_000];
    let img = image("XFILES1", &[("DATA1.CAB", &cab), ("XV/1.xmv", b"m")], false, 2048);
    std::fs::write(d.join("cd1.iso"), img).unwrap();
    let ds = DataSet::open(&[d.join("cd1.iso")]).unwrap();
    let p = ds.check();
    let fatal: Vec<&String> = p.iter().filter(|x| x.0).map(|x| &x.1).collect();
    assert_eq!(fatal.len(), 2, "{p:?}");
    assert!(
        fatal[0].contains("XFiles.hdb") && fatal[0].contains(".CAB") && fatal[0].contains("--data"),
        "{}",
        fatal[0]
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// Discs not given (here 3..7 of the set): one nonfatal warning lists their numbers.
#[test]
fn missing_discs_are_reported() {
    let d = tmp("navs");
    std::fs::write(d.join("cd1.iso"), disc1()).unwrap();
    std::fs::write(d.join("cd2.iso"), disc2()).unwrap();
    let ds = DataSet::open(&[d.join("cd1.iso"), d.join("cd2.iso")]).unwrap();
    let p = ds.check();
    let warning = ds.cd_warning().unwrap();
    assert!(warning.contains("3, 4, 5, 6, 7"), "{warning}");
    assert!(p.contains(&(false, warning)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn launcher_addons_recover_the_matching_first_cd() {
    for name in ["X-Files DE CD #.iso", "XFiles-TheGame_CD#of7.iso"] {
        let d = tmp(name);
        let path = |n: u32| d.join(name.replace('#', &n.to_string()));
        std::fs::write(path(1), disc1()).unwrap();
        let mut addons = Vec::new();
        for n in 2..=7 {
            let nav = format!("NAV{n}.NMV");
            std::fs::write(path(n), image(&format!("XFILES{n}"), &[(&nav, b"nav")], false, 2048)).unwrap();
            addons.push(path(n));
        }
        addons.reverse();
        let ds = DataSet::open(&addons).unwrap();
        assert_eq!(ds.read(Path::new("xfiles.hdb")).unwrap(), b"hdb-1");
        assert_eq!(ds.read(Path::new("xfiles.gam")).unwrap(), b"gam-1");
        assert!(ds.check().iter().all(|(fatal, _)| !fatal));
        assert_eq!(ds.cd_warning(), None);
        // Dropping CD2 on Add-ons can replace the main CD1 selection, passing CD2 twice.
        addons.insert(0, path(2));
        let duplicate = DataSet::open(&addons).unwrap();
        assert_eq!(duplicate.read(Path::new("xfiles.hdb")).unwrap(), b"hdb-1");
        assert_eq!(duplicate.images.len(), 7);
        addons[0] = path(1);
        assert_eq!(DataSet::open(&addons).unwrap().images.len(), 7);
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn any_cd_or_the_folder_opens_the_set_without_a_naming_convention() {
    let d = tmp("any-cd");
    let names = ["alpha.iso", "two.bin", "movie.img", "D.ISO", "more.mdf", "six.iso", "final.iso"];
    for (i, name) in names.iter().enumerate() {
        let n = i + 1;
        let bytes = if n == 1 { disc1() } else {
            image(&format!("XFILES{n}"), &[(&format!("NAV{n}.NMV"), &[n as u8])], false, 2048)
        };
        std::fs::write(d.join(name), bytes).unwrap();
    }
    std::fs::write(d.join("other.iso"), image("UNRELATED", &[("README.TXT", b"x")], false, 2048)).unwrap();
    for path in names.map(|s| d.join(s)).into_iter().chain([d.clone()]) {
        let ds = DataSet::open(&[path]).unwrap();
        assert_eq!(ds.read(Path::new("xfiles.hdb")).unwrap(), b"hdb-1");
        assert!(ds.cd_warning().is_none());
        for n in 2..=7 {
            assert_eq!(ds.read(Path::new(&format!("NAV{n}.NMV"))).unwrap(), [n]);
        }
    }
    std::fs::create_dir(d.join("nested")).unwrap();
    std::fs::rename(d.join(names[6]), d.join("nested").join(names[6])).unwrap();
    assert!(DataSet::open(&[d.clone()]).unwrap().cd_warning().is_none());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn ambiguous_or_unrelated_images_are_not_merged() {
    let d = tmp("unrelated");
    let second = d.join("DE 2.iso");
    std::fs::write(&second, disc2()).unwrap();
    let first = d.join("EN 1.iso");
    std::fs::write(&first, disc1()).unwrap();
    for src in [&d, &second] {
        assert!(DataSet::open(std::slice::from_ref(src)).err().unwrap().contains("one edition"));
    }
    std::fs::remove_file(first).unwrap();
    std::fs::write(d.join("another.iso"), disc2()).unwrap();
    assert!(DataSet::open(&[d.clone()]).err().unwrap().contains("disc 2"));
    std::fs::remove_file(d.join("another.iso")).unwrap();
    let dvd = d.join("dvd.iso");
    std::fs::write(&dvd, image("XFILES1", &[("English/MININST/XFiles.hdb", b"dvd"),
        ("English/MININST/XFiles.gam", b"gam")], false, 2048)).unwrap();
    let standalone = DataSet::open(&[dvd.clone()]).unwrap();
    assert_eq!(standalone.read(Path::new("XFiles.hdb")).unwrap(), b"dvd");
    assert!(!standalone.is_file(Path::new("NAV2.NMV")));
    assert!(standalone.cd_warning().is_none());
    assert!(DataSet::open(&[d.clone()]).is_err());
    let first = d.join("DE 1.iso");
    std::fs::write(&first, image("XFILES1", &[("MININST/XFiles.hdb", b"hdb"), ("NAV1.NMV", b"n")], false, 2048)).unwrap();
    assert!(!DataSet::open(&[second.clone()]).unwrap().is_file(Path::new("XFiles.hdb")));
    std::fs::write(&first, image("OTHER", &[("MININST/XFiles.hdb", b"hdb"),
        ("MININST/XFiles.gam", b"gam"), ("NAV1.NMV", b"n")], false, 2048)).unwrap();
    assert!(!DataSet::open(&[second.clone()]).unwrap().is_file(Path::new("XFiles.hdb")));
    std::fs::write(&first, disc1()).unwrap();
    assert_eq!(DataSet::open(&[second]).unwrap().read(Path::new("XFiles.hdb")).unwrap(), b"hdb-1");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn manual_addons_in_separate_folders_keep_their_paths() {
    let d = tmp("separate");
    let a = d.join("one.iso");
    let b = d.join("other/two.iso");
    std::fs::create_dir(d.join("other")).unwrap();
    std::fs::write(&a, disc1()).unwrap();
    std::fs::write(&b, disc2()).unwrap();
    std::fs::write(d.join("different.iso"), disc2()).unwrap();
    let ds = DataSet::open(&[a, b.clone()]).unwrap();
    assert_eq!(ds.images[1].path, dunce::canonicalize(b).unwrap());
    assert_eq!(ds.read(Path::new("XV/2.xmv")).unwrap(), b"movie-2");
    std::fs::remove_dir_all(d).unwrap();
}

/// Without disc 1 (movies only): the fatal message points at the first disc.
#[test]
fn missing_first_disc_is_reported() {
    let d = tmp("nodisc1");
    std::fs::write(d.join("cd2.iso"), disc2()).unwrap();
    let ds = DataSet::open(&[d.join("cd2.iso")]).unwrap();
    let p = ds.check();
    let fatal: Vec<&String> = p.iter().filter(|x| x.0).map(|x| &x.1).collect();
    assert_eq!(fatal.len(), 2, "{p:?}");
    assert!(fatal[0].contains("XFiles.hdb") && fatal[0].contains("disc 1"), "{}", fatal[0]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Through the core's file access: mounted, the virtual folder works for `MediaLib` and `xf::io`; it is read-only;
/// other paths still reach the real file system.
#[test]
fn mounted_through_io() {
    let d = tmp("io");
    std::fs::write(d.join("cd1.iso"), disc1()).unwrap();
    std::fs::write(d.join("cd2.iso"), disc2()).unwrap();
    let root = xf::vfs::data_root(&[d.join("cd1.iso"), d.join("cd2.iso")], &mut |_| {}).unwrap();
    assert_eq!(xf::io::read(&root.join("XFILES.hdb")).unwrap(), b"hdb-1");
    assert_eq!(xf::io::read_range(&root.join("XV/2.xmv"), 6, 10).unwrap(), b"2");
    let lib = xf::media::MediaLib::new(&root);
    assert_eq!(xf::io::read(lib.find("xv/2.XMV").unwrap()).unwrap(), b"movie-2");
    assert_eq!(xf::io::read(lib.find("nav1.nmv").unwrap()).unwrap(), b"nav-1");
    assert!(lib.find("MININST/XFiles.hdb").is_none());
    assert!(xf::io::write(&root.join("x.x"), b"no").is_err());
    let real = d.join("real.txt");
    xf::io::write(&real, b"yes").unwrap();
    assert_eq!(xf::io::read(&real).unwrap(), b"yes");
    // A folder without CD1 cannot start. Do not reach up to the parent for it.
    let partial = d.join("partial");
    std::fs::create_dir(&partial).unwrap();
    std::fs::write(partial.join("cd2.iso"), disc2()).unwrap();
    let e = xf::vfs::data_root(&[partial.join("cd2.iso")], &mut |_| {}).unwrap_err();
    assert!(e.contains("XFiles.hdb") && e.contains("Missing CD(s): 1, 3, 4, 5, 6, 7"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The user's own images (not distributed): `XF_TEST_IMAGES` (a path list, e.g. the RU CDs or the EN DVD image).
/// Opens the merged data, the HDB and GAM, and the movie index.
#[test]
#[ignore]
fn real_images() {
    let src = xf::vfs::env_sources("XF_TEST_IMAGES");
    if src.is_empty() {
        eprintln!("no disc images (set XF_TEST_IMAGES): skipped");
        return;
    }
    let root = xf::vfs::data_root(&src, &mut |l| eprintln!("{l}")).unwrap();
    let _h = xf::hdb::Hdb::open(root.join("XFiles.hdb")).unwrap();
    let _g = xf::hdb::Hdb::open(root.join("XFiles.gam")).unwrap();
    let lib = xf::media::MediaLib::new(&root);
    let movies = lib.entries().filter(|(k, _)| k.starts_with("xv/")).count();
    eprintln!("HDB and GAM open, {movies} files in XV/");
    assert!(movies > 100);
    assert!(lib.find("nav1.nmv").is_some());
}

/// A made-up setup program: the game's files (group 1: a stored database, packed others, one in a sub-folder) and
/// the installer's own picture (group 2). Big enough to be taken as an installer.
fn setup_exe(hdb: &[u8]) -> Vec<u8> {
    let filler: Vec<u8> = (0..80_000u32).map(|i| (i * 7 % 251) as u8).collect();
    xf::gentee::build(
        &[
            ("XFiles.hdb", 1, hdb, false),
            ("XFiles.gam", 1, b"gam-setup", true),
            ("XFilesT.dll", 1, &filler, true),
            ("Fonts/Jrn.ttr", 1, b"font", false),
            ("SETUP.BMP", 2, b"BM-picture", true),
        ],
        100,
    )
}

/// A disc whose game files are only inside its installer: they are read from the installer archive, in memory,
/// merged with the disc's media folders; the installer's own files stay out.
#[test]
fn installer_on_disc() {
    let d = tmp("setup");
    let hdb: Vec<u8> = (0..70_000u32).map(|i| (i % 253) as u8).collect();
    let exe = setup_exe(&hdb);
    let img = image(
        "XFILES DVD",
        &[("Setup.exe", &exe), ("Autorun.exe", b"MZ-not-a-setup"), ("XV/1.xmv", b"movie-1"), ("NAV1.NMV", b"nav-1")],
        true,
        2048,
    );
    std::fs::write(d.join("dvd.iso"), &img).unwrap();
    let ds = DataSet::open(&[d.join("dvd.iso")]).unwrap();
    let layers = ds.describe();
    assert_eq!(layers.len(), 2, "{layers:?}");
    assert!(layers[0].ends_with("[XFILES DVD]/Setup.exe (inside the installer)"), "{layers:?}");
    assert!(ds.read(Path::new("xfiles.HDB")).unwrap() == hdb);
    assert_eq!(ds.read(Path::new("XFiles.gam")).unwrap(), b"gam-setup");
    assert_eq!(ds.size(Path::new("xfilest.dll")).unwrap(), 80_000);
    let mut b = [0u8; 3];
    assert_eq!(ds.read_at(Path::new("XFILES.HDB"), 69_998, &mut b).unwrap(), 2);
    assert_eq!(b[..2], hdb[69_998..]);
    assert_eq!(ds.read(Path::new("fonts/JRN.TTR")).unwrap(), b"font");
    assert!(ds.is_dir(Path::new("Fonts")) && !ds.is_file(Path::new("fonts")));
    assert!(ds.read(Path::new("SETUP.BMP")).is_err());
    let mut top: Vec<String> = ds.read_dir(Path::new("")).unwrap().into_iter().map(|e| e.name.to_lowercase()).collect();
    top.sort();
    assert_eq!(top, ["autorun.exe", "fonts", "nav1.nmv", "setup.exe", "xfiles.gam", "xfiles.hdb", "xfilest.dll", "xv"]);
    let fonts = ds.read_dir(Path::new("FONTS")).unwrap();
    assert_eq!((fonts.len(), fonts[0].name.as_str(), fonts[0].is_dir), (1, "Jrn.ttr", false));
    assert!(ds.check().iter().all(|(fatal, _)| !fatal), "{:?}", ds.check());

    // a copy of the disc in a folder: the same
    let dir = d.join("copy");
    std::fs::create_dir_all(dir.join("XV")).unwrap();
    std::fs::write(dir.join("SETUP.EXE"), &exe).unwrap();
    std::fs::write(dir.join("XV/1.xmv"), b"movie-1").unwrap();
    std::fs::write(dir.join("NAV1.NMV"), b"nav-1").unwrap();
    let ds = DataSet::open(std::slice::from_ref(&dir)).unwrap();
    assert!(ds.read(Path::new("XFiles.hdb")).unwrap() == hdb);
    assert_eq!(ds.read(Path::new("xv/1.xmv")).unwrap(), b"movie-1");

    // the database on the disc as a plain file: the installer is not read
    let img = image("XFILES1", &[("Setup.exe", &exe), ("XFiles.hdb", b"hdb-disc"), ("XV/1.xmv", b"m")], true, 2048);
    std::fs::write(d.join("plain.iso"), &img).unwrap();
    let ds = DataSet::open(&[d.join("plain.iso")]).unwrap();
    assert_eq!(ds.describe().len(), 1);
    assert_eq!(ds.read(Path::new("XFiles.hdb")).unwrap(), b"hdb-disc");
    assert!(ds.read(Path::new("XFiles.gam")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// The user's own image of a disc whose game files are inside a Gentee installer (`XF_SETUP_ISO`, e.g. a DVD of the
/// Russian edition): the files come out of the installer, every packed entry decodes to its stated size (the PPMd
/// decoder on real data), the HDB and GAM open. Skipped without the image.
#[test]
fn setup_image() {
    let src = xf::vfs::env_sources("XF_SETUP_ISO");
    if src.is_empty() {
        eprintln!("skipping: XF_SETUP_ISO (a disc image with the game inside its installer) not set");
        return;
    }
    let ds = DataSet::open(&src).unwrap();
    assert!(ds.describe()[0].ends_with("(inside the installer)"), "{:?}", ds.describe());
    assert!(ds.check().iter().all(|(fatal, _)| !fatal), "{:?}", ds.check());
    let img = &ds.images[0];
    let setup = img.lookup(img.root(), Path::new("setup.exe")).expect("Setup.exe on the image");
    let s = xf::gentee::Setup::open(Box::new(xf::gentee::IsoSource(img.clone(), setup))).unwrap();
    let mut packed = 0;
    for (i, e) in s.entries.iter().enumerate() {
        let b = s.read(i).unwrap();
        assert_eq!(b.len() as u64, e.size, "{}", e.name);
        packed += !e.stored as usize;
    }
    eprintln!("{} entries, {packed} packed, all decoded", s.entries.len());
    assert!(packed > 0);
    let root = xf::vfs::data_root(&src, &mut |l| eprintln!("{l}")).unwrap();
    let _h = xf::hdb::Hdb::open(root.join("XFiles.hdb")).unwrap();
    let _g = xf::hdb::Hdb::open(root.join("XFiles.gam")).unwrap();
    for f in ["XFiles.exe", "XFilesT.dll", "Jrn.ttr", "Hcd.ttr"] {
        assert!(xf::io::read(&root.join(f)).is_ok_and(|b| !b.is_empty()), "{f}");
    }
}
