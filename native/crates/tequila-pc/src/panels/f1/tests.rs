use super::*;

/// One picture as a PNG file, over a grey that stands for the game.
pub(in crate::panels) fn png(path: &Path, output: [u32; 2], pane: &crate::panels::Pane) {
    let [w, h] = output;
    let mut rows = Vec::new();
    for y in 0..h {
        rows.push(0u8);
        for x in 0..w {
            let (px, py) = (x.wrapping_sub(pane.at[0]), y.wrapping_sub(pane.at[1]));
            let texel = if px < pane.size[0] && py < pane.size[1] { pane.texels[(py * pane.size[0] + px) as usize] } else { 0 };
            let under = 96 * (255 - (texel >> 24)) / 255;
            rows.extend([16, 8, 0].map(|at| ((texel >> at & 255) + under).min(255) as u8));
        }
    }
    let crc = |bytes: &[u8]| {
        !bytes.iter().fold(!0u32, |c, &b| (0..8).fold(c ^ u32::from(b), |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
    };
    let (a, b) = rows.iter().fold((1u32, 0u32), |(a, b), &v| ((a + u32::from(v)) % 65521, (b + (a + u32::from(v)) % 65521) % 65521));
    let mut packed = vec![0x78, 1];
    let last = rows.chunks(65535).count() - 1;
    for (i, part) in rows.chunks(65535).enumerate() {
        packed.push(u8::from(i == last));
        packed.extend((part.len() as u16).to_le_bytes());
        packed.extend((!(part.len() as u16)).to_le_bytes());
        packed.extend(part);
    }
    packed.extend((b << 16 | a).to_be_bytes());
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    for (kind, data) in [(b"IHDR", head), (b"IDAT", packed), (b"IEND", Vec::new())] {
        let chunk = [&kind[..], &data].concat();
        file.extend((data.len() as u32).to_be_bytes());
        file.extend(&chunk);
        file.extend(crc(&chunk).to_be_bytes());
    }
    std::fs::write(path, file).unwrap();
}

/// (The menu and its settings are there once in a program, so all of it is one test.)
#[test]
fn the_menu_opens_changes_what_it_shows_and_closes() {
    let theirs = crate::panels::tequila::tests::Theirs::new();
    let folder = std::env::temp_dir().join(format!("tequila-menu-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(crate::settings::own::MENU_FILE), "language = en\n").unwrap();
    let file = folder.join("settings.ini");
    crate::settings::load(file.clone());
    load(file.clone());
    let output = [2560, 1440];
    let press = |what| {
        input_with_state(what, 0, &[]);
        input_with_state(0, 0, &[])
    };
    assert!(!input_with_state(0, 0, &[]) && overlay::painted((output[0], output[1])).is_none());
    assert!(press(TOGGLE) && menu_open());

    let pictures = std::env::var_os("LARP_TEST_PICTURES").map(PathBuf::from);
    for page in 0..12 {
        let pane = overlay::painted((output[0], output[1])).expect("the menu can be painted");
        assert!(pane.texels.iter().any(|t| t >> 24 == 255) && pane.at[0] + pane.size[0] <= output[0] && pane.at[1] + pane.size[1] <= output[1]);
        if let Some(to) = &pictures {
            png(&to.join(format!("menu-{page:02}.png")), output, &pane);
        }
        press(NEXT_PAGE);
    }

    // A key that goes down and up at once counts once, however long nobody looks.
    let mut panels = crate::panels::Panels::default();
    let mut key = |vk, down| panels.turn(Some(crate::panels::Event::Key { vk, down }), std::time::Instant::now());
    let page = || look::page_now(state().as_ref().unwrap());
    let before = page();
    key(0x22, true);
    key(0x22, false);
    assert_eq!(page(), before + 1);
    key(0x21, true);
    key(0x21, false);
    assert_eq!(page(), before);

    // What is chosen in it is in the settings, and in their file.
    let option = |key: &str| state().as_ref().unwrap().opts.iter().position(|o| o.def.key == key).unwrap();
    let kept = || std::fs::read_to_string(&file).unwrap();
    let crowd = option("crowd_density");
    menu::change(state().as_mut().unwrap(), crowd, Some(0));
    let word = SETTINGS[crowd].choices[0].text;
    assert!(kept().contains(&format!("crowd_density = {word}")), "{}", kept());
    let row = extra::start("vignette").unwrap();
    let before = extra::current(state().as_ref().unwrap(), row);
    extra::set(state().as_mut().unwrap(), row, 1 - before);
    assert_eq!(extra::current(state().as_ref().unwrap(), row), 1 - before);
    for (page, row, why) in look::dim_rows(state().as_ref().unwrap()) {
        println!("dim: {page} / {row}: {why}");
    }
    // The language of its texts is chosen in it, and kept.
    let language = option("language");
    let german = SETTINGS[language].choices.iter().position(|c| c.text == "de");
    menu::change(state().as_mut().unwrap(), language, german);
    assert_eq!(i18n::language(), "de");
    assert!(std::fs::read_to_string(folder.join(crate::settings::own::MENU_FILE)).unwrap().contains("language = de"));
    let english = SETTINGS[language].choices.iter().position(|c| c.text == "en");
    menu::change(state().as_mut().unwrap(), language, english);
    // The trainer's rows are the trainer's.
    let trainer = crate::trainer::action_index("invincible_vehicle").unwrap();
    assert!(base::ready::not_ready(state().as_ref().unwrap(), look::Item::Trainer(trainer)).is_none());
    trainer::set(&file, trainer, true);
    assert!(crate::trainer::is_on(trainer));
    trainer::set(&file, trainer, false);

    assert!(!press(TOGGLE) && !menu_open() && overlay::painted((output[0], output[1])).is_none());
    // (That the menu is closed is known to the window too.)
    key(0x21, false);
    assert!(!crate::panels::open());

    // amertune's own F10, which is there without the switch for the imported one.
    let _one = theirs.over();
    for language in ["en", "fr"] {
        std::fs::write(folder.join(crate::settings::own::MENU_FILE), format!("language = {language}\n")).unwrap();
        load(file.clone());
        assert!(press(TOGGLE) && menu_open());
        let names = look::names(state().as_ref().unwrap());
        assert_eq!(names.first().map(|(tab, _)| *tab), Some("look.tab.display"));
        assert_eq!(names.last().map(|(tab, _)| *tab), Some("look.tab.frames"));
        assert_eq!(names.len(), 7, "{names:?}");
        assert_eq!(look::dim_rows(state().as_ref().unwrap()), [], "what does nothing is left out");
        let quality = menu::value_shown(state().as_ref().unwrap(), "upscaler_mode");
        assert!(quality.contains(if language == "en" { "(quality)" } else { "(qualité)" }), "the menu says what the renderer does: {quality}");
        if language == "en" {
            names.iter().for_each(|(tab, rows)| println!("{tab}: {}", rows.join(" | ")));
        }
        for page in 0..names.len() {
            assert_eq!(look::page_now(state().as_ref().unwrap()), page);
            let pane = overlay::painted((output[0], output[1])).expect("the menu can be painted");
            if let Some(to) = &pictures {
                png(&to.join(format!("amertune-{language}-{page}.png")), output, &pane);
            }
            press(NEXT_PAGE);
        }
        // Neither the tools (T, a pad's View) nor the simple view can be reached.
        let before = look::page_now(state().as_ref().unwrap());
        input_with_state(0, 0, &[0x54]);
        input_with_state(0, 2, &[]);
        input_with_state(0, 0, &[]);
        let there = |s: &State| s.menu.look.expert && !look::studio::active(s);
        assert!(there(state().as_ref().unwrap()) && look::page_now(state().as_ref().unwrap()) == before);
        // Up from the first row is the bar, whose settings can be exported there.
        press(UP);
        if let Some(to) = &pictures {
            png(&to.join(format!("amertune-{language}-bar.png")), output, &overlay::painted((output[0], output[1])).unwrap());
        }
        assert!(!press(TOGGLE) && !menu_open());
    }
    // The same rows for the game's own Settings screen: each in a slot of its own, which its text's number has room for.
    let mut slots = Vec::new();
    for key in ["look.tab.display", "look.tab.controls", "look.tab.first_person", "look.tab.hud", "look.tab.memory", "look.tab.upscaling", "look.tab.frames", KEYS_TAB] {
        let sections = on_screen(key).unwrap();
        assert!(!sections.is_empty() && sections.iter().all(|(title, rows)| !title.is_empty() && !rows.is_empty()), "{key}");
        for (slot, row) in sections.iter().flat_map(|(_, rows)| rows) {
            assert!(!row.title.is_empty() && !row.title.contains("look.") && (0..=row.max).contains(&row.current), "{key}: {}", row.title);
            slots.push(*slot);
        }
        println!("{}: {}", screen_tab_name(key), sections.iter().map(|(title, rows)| format!("{title} ({})", rows.len())).collect::<Vec<_>>().join(" | "));
    }
    let many = slots.len();
    slots.sort_unstable();
    slots.dedup();
    assert!(slots.len() == many && slots.last().is_some_and(|&last| last < 0x4000));
    // What is chosen there is what the menu has, and in the file.
    let traffic = SETTINGS[option("traffic_density")];
    let label = format!("{}: ", menu::setting_label(&traffic));
    let there = || on_screen("look.tab.upscaling").unwrap().into_iter().flat_map(|(_, rows)| rows).find(|(_, row)| row.title.starts_with(&label)).unwrap();
    let (slot, row) = there();
    assert!(row.current == 0 && row.default == Some(0) && !row.locked);
    assert!(set_on_screen(slot, 1) && there().1.current == 1);
    assert!(kept().contains(&format!("traffic_density = {}", traffic.choices[0].text)), "{}", kept());
    std::fs::remove_dir_all(&folder).unwrap();
}
