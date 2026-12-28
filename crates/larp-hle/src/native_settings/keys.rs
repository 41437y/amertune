//! The Settings screen's "Keyboard and mouse" tab (amertune): the keys of
//! `controls.ini`, read and written as the F10 menu does
//! (`crate::modules::gameinput::mouse`). A row given its second value waits
//! for a key; the title gets no input until that key is up again.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::catalog::{Kind, View};
use crate::modules::gameinput::mouse::{self, ControlsMode, Profile};

/// The first slot of the tab's rows, past the F10 menu's.
pub(super) const FIRST: usize = 0x3000;
const LAYOUT: usize = 0;
const RESET: usize = 1;
const ACTIONS: usize = 2;

const ESCAPE: u8 = 0x1B;
const DELETE: u8 = 0x2E;
const F10: u8 = 0x79;

/// No key pressed for this long: the wait ends, nothing changed.
const LISTEN: Duration = Duration::from_secs(10);
/// The longest a key still down holds the title's input before and after the wait.
const RELEASE: Duration = Duration::from_secs(3);

/// Where an action works: only two of one place get in each other's way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Foot,
    Vehicle,
    Aircraft,
    Menus,
}

impl Place {
    fn meets(self, other: Place) -> bool {
        self == other || matches!((self, other), (Place::Foot, Place::Menus) | (Place::Menus, Place::Foot))
    }
}

struct Action {
    key: &'static str,
    place: Place,
    fr: &'static str,
    en: &'static str,
}

const fn a(place: Place, key: &'static str, fr: &'static str, en: &'static str) -> Action {
    Action { key, place, fr, en }
}

use Place::{Aircraft, Foot, Menus, Vehicle};
static LIST: &[Action] = &[
    a(Foot, "move_up", "Avancer / Accélérer", "Move forward / Accelerate"),
    a(Foot, "move_down", "Reculer / Freiner", "Move backward / Brake"),
    a(Foot, "move_left", "Aller à gauche", "Move left"),
    a(Foot, "move_right", "Aller à droite", "Move right"),
    a(Foot, "walk", "Marcher (maintenir)", "Walk (hold)"),
    a(Foot, "crouch", "Courir (L3)", "Sprint (L3)"),
    a(Foot, "sprint", "Sauter / Confirmer (A)", "Jump / Confirm (A)"),
    a(Foot, "reload", "S'accroupir / Retour (B)", "Crouch / Back (B)"),
    a(Foot, "jump", "Mêlée (X)", "Melee (X)"),
    a(Foot, "melee", "Mêlée, autre touche (X)", "Melee, another key (X)"),
    a(Foot, "enter_vehicle", "Interagir / Véhicule (Y)", "Interact / Vehicle (Y)"),
    a(Foot, "interact", "Action (croix droite)", "Action (D-pad right)"),
    a(Foot, "weapon_wheel", "Roue des armes (LB)", "Weapon wheel (LB)"),
    a(Foot, "cover", "Se couvrir (RB)", "Take cover (RB)"),
    a(Foot, "aim_key", "Viser au clavier (LT)", "Aim with a key (LT)"),
    a(Foot, "shoot_key", "Tirer au clavier (RT)", "Shoot with a key (RT)"),
    a(Foot, "weapon_1", "Arme 1 : mains nues", "Weapon 1: bare hands"),
    a(Foot, "weapon_2", "Arme 2 : corps à corps", "Weapon 2: melee"),
    a(Foot, "weapon_3", "Arme 3 : armes de poing", "Weapon 3: handguns"),
    a(Foot, "weapon_4", "Arme 4 : outils", "Weapon 4: tools"),
    a(Foot, "weapon_5", "Arme 5 : armes longues", "Weapon 5: long guns"),
    a(Foot, "weapon_6", "Arme 6 : projectiles et autres", "Weapon 6: throwables and others"),
    a(Foot, "quick_throw", "Lancer rapide / Détoner", "Quick throw / Detonate"),
    a(Foot, "switch_shoulder", "Changer d'épaule (en visant)", "Switch shoulder (while aiming)"),
    a(Foot, "dive", "Plonger (en nageant)", "Dive (while swimming)"),
    a(Foot, "focus", "Capacité spéciale (L3 + R3)", "Special ability (L3 + R3)"),
    a(Foot, "left_stick_drag", "Énigme : stick gauche à la souris", "Puzzle: left stick with the mouse"),
    a(Foot, "right_stick_drag", "Énigme : stick droit à la souris", "Puzzle: right stick with the mouse"),
    a(Vehicle, "handbrake", "Frein à main (A)", "Handbrake (A)"),
    a(Vehicle, "horn", "Klaxon (L3)", "Horn (L3)"),
    a(Vehicle, "radio_wheel", "Radio / Menu du véhicule (croix gauche)", "Radio / Vehicle menu (D-pad left)"),
    a(Vehicle, "headlights", "Phares (X)", "Headlights (X)"),
    a(Vehicle, "vehicle_aim", "Viser sans freiner", "Aim without braking"),
    a(Aircraft, "flight_throttle_up", "Accélérer / Monter (RT)", "Throttle up / Climb (RT)"),
    a(Aircraft, "flight_throttle_down", "Freiner / Descendre (LT)", "Throttle down / Descend (LT)"),
    a(Aircraft, "flight_yaw_left", "Pivoter à gauche (X)", "Yaw left (X)"),
    a(Aircraft, "flight_yaw_right", "Pivoter à droite (B)", "Yaw right (B)"),
    a(Aircraft, "flight_pitch_down", "Piquer (stick gauche)", "Nose down (left stick)"),
    a(Aircraft, "flight_pitch_up", "Cabrer (stick gauche)", "Nose up (left stick)"),
    a(Aircraft, "flight_roll_left", "Rouler à gauche (stick gauche)", "Roll left (left stick)"),
    a(Aircraft, "flight_roll_right", "Rouler à droite (stick gauche)", "Roll right (left stick)"),
    a(Aircraft, "flight_fire", "Tirer (RB)", "Fire (RB)"),
    a(Aircraft, "flight_gear", "Train d'atterrissage (L3)", "Landing gear (L3)"),
    a(Menus, "view", "Changer de vue", "Change view"),
    a(Menus, "look_behind", "Regarder derrière (R3)", "Look behind (R3)"),
    a(Menus, "right_stick_mouse", "Souris en stick droit (maintenir)", "Mouse as right stick (hold)"),
    a(Menus, "menu", "Menu pause (Menu)", "Pause menu (Menu)"),
    a(Menus, "pause", "Menu pause, autre touche (Menu)", "Pause menu, another key (Menu)"),
    a(Menus, "map", "Carte", "Map"),
    a(Menus, "confirm", "Confirmer, autre touche (A)", "Confirm, another key (A)"),
    a(Menus, "cancel", "Retour, autre touche (B)", "Back, another key (B)"),
    a(Menus, "dpad_up", "Téléphone / Haut (croix haut)", "Phone / Up (D-pad up)"),
    a(Menus, "dpad_down", "Bas (croix bas)", "Down (D-pad down)"),
    a(Menus, "dpad_left", "Gauche (croix gauche)", "Left (D-pad left)"),
    a(Menus, "dpad_right", "Droite (croix droite)", "Right (D-pad right)"),
];

fn french() -> bool {
    larp_core::i18n::language() == "fr"
}

fn say(fr: &'static str, en: &'static str) -> &'static str {
    if french() { fr } else { en }
}

pub(super) fn name() -> &'static str {
    say("Clavier et souris", "Keyboard and mouse")
}

/// A key as a French keyboard has it.
fn shown(key: &str) -> &str {
    if !french() {
        return key;
    }
    match key {
        "Space" => "Espace",
        "Shift" => "Maj",
        "Enter" => "Entrée",
        "Esc" => "Échap",
        "Backspace" => "Retour arrière",
        "Delete" => "Suppr",
        "Insert" => "Inser",
        "CapsLock" => "Verr. Maj",
        "PageUp" => "Page haut",
        "PageDown" => "Page bas",
        "End" => "Fin",
        "Up" => "Flèche haut",
        "Down" => "Flèche bas",
        "Left" => "Flèche gauche",
        "Right" => "Flèche droite",
        "Mouse1" => "Clic gauche",
        "Mouse2" => "Clic droit",
        "Mouse3" => "Clic molette",
        "Mouse4" => "Souris 4",
        "Mouse5" => "Souris 5",
        other => other,
    }
}

const WEAPONS: [&str; 6] = ["weapon_1", "weapon_2", "weapon_3", "weapon_4", "weapon_5", "weapon_6"];

/// The keys of an action, with the digits the layer gives the D-pad: in play too when no weapon is
/// on them.
fn keys_of(action: &Action, vks: &impl Fn(&str) -> Vec<u8>) -> Vec<u8> {
    let mut keys = vks(action.key);
    let digit = match action.key {
        "dpad_up" => b'1',
        "dpad_down" => b'2',
        "dpad_left" => b'3',
        "dpad_right" => b'4',
        _ => return keys,
    };
    if !WEAPONS.iter().any(|key| vks(key).contains(&digit)) {
        keys.push(digit);
    }
    keys
}

/// Two actions one key can do, each in its moment: the shoulder only while the right button aims,
/// the dive only in the water.
fn apart(a: &str, b: &str) -> bool {
    [("switch_shoulder", "shoot_key"), ("dive", "reload")].iter().any(|&(x, y)| (a, b) == (x, y) || (a, b) == (y, x))
}

/// Whether two actions on one key get in each other's way: those of one place, and the keys to move
/// and shoot, which steer, drive and brake too, with those of a vehicle.
fn clash(a: &Action, b: &Action) -> bool {
    let drives = |x: &Action| x.key.starts_with("move_") || matches!(x.key, "aim_key" | "shoot_key");
    a.place.meets(b.place) || (drives(a) && b.place == Place::Vehicle) || (drives(b) && a.place == Place::Vehicle)
}

/// The other actions that share a key with `LIST[at]` where it works.
fn shared(at: usize, vks: impl Fn(&str) -> Vec<u8>) -> Vec<&'static Action> {
    let mine = keys_of(&LIST[at], &vks);
    LIST.iter()
        .enumerate()
        .filter(|(i, other)| {
            *i != at
                && clash(other, &LIST[at])
                && !apart(other.key, LIST[at].key)
                && keys_of(other, &vks).iter().any(|k| mine.contains(k))
        })
        .map(|(_, other)| other)
        .collect()
}

/// What the other actions become when `LIST[at]` takes the key `vk`: one that had it gets the key
/// `LIST[at]` had (none if that is another's too), so that no key does two things at once.
fn exchanged(at: usize, vk: u8, vks: impl Fn(&str) -> Vec<u8>) -> Vec<(&'static str, Vec<u8>)> {
    let old = vks(LIST[at].key).first().copied().filter(|&old| old != vk);
    LIST.iter()
        .enumerate()
        .filter(|(i, o)| *i != at && o.key != "menu" && clash(o, &LIST[at]) && !apart(o.key, LIST[at].key))
        .filter_map(|(i, o)| {
            let mut keys = vks(o.key);
            let place = keys.iter().position(|&k| k == vk)?;
            let taken = |old: &u8| {
                LIST.iter().enumerate().any(|(n, x)| n != at && n != i && clash(x, o) && vks(x.key).contains(old))
            };
            match old.filter(|old| !taken(old)) {
                Some(old) => keys[place] = old,
                None => {
                    keys.remove(place);
                }
            }
            Some((o.key, keys))
        })
        .collect()
}

fn view(title: String, help: String, current: i32, max: i32, locked: bool) -> View {
    View { title, help, current, max, default: None, kind: Kind::Choice, locked }
}

/// The tab's sections, titled, with their rows by slot.
pub(super) fn sections() -> Vec<(String, Vec<(usize, View)>)> {
    let locked = mouse::controls_mode() == ControlsMode::Pad;
    let pad_only = say(
        "Clavier et souris désactivés : LARP_CONTROLS=pad est réglé au lancement du jeu.",
        "Keyboard and mouse are off: LARP_CONTROLS=pad is set when the game starts.",
    );
    let help = |text: &str| if locked { pad_only.to_owned() } else { text.to_owned() };
    let profile = mouse::profile();
    let profile_name = match profile {
        Profile::Classic => say("Classique", "Classic"),
        Profile::Modern => say("Moderne", "Modern"),
        Profile::Custom => say("Personnalisée", "Custom"),
    };
    let mut out = vec![(
        say("DISPOSITION", "LAYOUT").to_owned(),
        vec![
            (
                FIRST + LAYOUT,
                view(
                    format!("{}: {profile_name}", say("Disposition", "Layout")),
                    help(say(
                        "Classique ou Moderne remplacent toutes les touches. Changer une seule touche passe en Personnalisée.",
                        "Classic or Modern replace every key. Changing a single key makes it Custom.",
                    )),
                    Profile::ALL.iter().position(|p| *p == profile).unwrap_or(0) as i32,
                    Profile::ALL.len() as i32 - 1,
                    locked,
                ),
            ),
            (
                FIRST + RESET,
                view(
                    say("Remettre toutes les touches par défaut", "Reset every key").to_owned(),
                    help(say(
                        "Flèche droite : revenir à la disposition Classique. Dans les menus, les touches 1, 2, 3 et 4 servent toujours de croix.",
                        "Right: back to the Classic layout. In the menus, the keys 1, 2, 3 and 4 always work as the D-pad.",
                    )),
                    0,
                    1,
                    locked,
                ),
            ),
        ],
    )];
    let waiting = CAPTURE.lock().unwrap_or_else(|e| e.into_inner()).waiting();
    for (place, title) in [
        (Foot, say("À PIED", "ON FOOT")),
        (Vehicle, say("VÉHICULE", "VEHICLE")),
        (Aircraft, say("AVION ET HÉLICOPTÈRE", "PLANE AND HELICOPTER")),
        (Menus, say("CAMÉRA ET MENUS", "CAMERA AND MENUS")),
    ] {
        let rows = LIST.iter().enumerate().filter(|(_, action)| action.place == place).map(|(i, action)| {
            let label = say(action.fr, action.en);
            let value = if waiting == Some(i) {
                say("appuyez sur une touche...", "press a key...").to_owned()
            } else {
                let text = mouse::binding_text(action.key).unwrap_or_default();
                if text == "none" {
                    say("aucune", "none").to_owned()
                } else {
                    text.split(", ").map(shown).collect::<Vec<_>>().join(", ")
                }
            };
            let mut about = say(
                "Flèche droite, puis la nouvelle touche ou un bouton de souris (molette, 4 ou 5). Échap annule, Suppr retire la touche.",
                "Right, then the new key or a mouse button (wheel, 4 or 5). Esc cancels, Delete removes the key.",
            )
            .to_owned();
            if action.key == "menu" {
                about.push(' ');
                about.push_str(say("Échap reste toujours actif.", "Esc always stays."));
            }
            let others: Vec<_> = shared(i, mouse::binding_vks).iter().map(|o| say(o.fr, o.en)).collect();
            if !others.is_empty() {
                about.push_str(&format!(" {} {}.", say("Touche aussi utilisée pour :", "Key also used for:"), others.join(", ")));
            }
            (FIRST + ACTIONS + i, view(format!("{label}: {value}"), help(&about), 0, 1, locked))
        });
        out.push((title.to_owned(), rows.collect()));
    }
    out
}

/// The row `slot` given its value `to`.
pub(super) fn set(slot: usize, to: usize) {
    if mouse::controls_mode() == ControlsMode::Pad {
        return;
    }
    match slot - FIRST {
        LAYOUT => {
            if let Some(&p) = Profile::ALL.get(to).filter(|p| **p != mouse::profile()) {
                kept("layout", mouse::set_profile(p).map(|_| ()));
            }
        }
        RESET if to == 1 => kept("reset", mouse::set_profile(Profile::Classic).map(|_| ())),
        RESET => {}
        row if to == 1 && row - ACTIONS < LIST.len() => {
            mouse::set_capturing_rebind(true);
            CAPTURE.lock().unwrap_or_else(|e| e.into_inner()).start(row - ACTIONS, Instant::now());
        }
        _ => {}
    }
}

fn kept(what: &str, result: Result<(), String>) {
    match result {
        Ok(()) => tracing::info!(what, "keyboard and mouse tab: controls.ini written"),
        Err(e) => tracing::warn!(what, %e, "keyboard and mouse tab: controls.ini not written, the change lasts until the game closes"),
    }
}

/// The keys written for an answer: Esc always opens the pause menu.
fn text_for(key: &str, vk: Option<u8>) -> String {
    let name = vk.map(mouse::key_name);
    match (key, name) {
        ("menu", Some(name)) => format!("Esc, {name}"),
        ("menu", None) => "Esc".to_owned(),
        (_, Some(name)) => name,
        (_, None) => "none".to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Key(u8),
    Remove,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
enum Capture {
    Idle,
    /// The press that chose the row is still down.
    Armed(usize, Instant),
    Listening(usize, Instant),
    /// Answered: the title sees nothing of the answer's key.
    Release(Instant),
}

static CAPTURE: Mutex<Capture> = Mutex::new(Capture::Idle);

/// What is down at a poll of the input.
struct Down<'a> {
    keys: &'a [u8],
    mouse: Option<u8>,
    pad: bool,
    focused: bool,
}

impl Capture {
    fn start(&mut self, at: usize, now: Instant) {
        *self = Capture::Armed(at, now);
    }

    fn waiting(&self) -> Option<usize> {
        match *self {
            Capture::Armed(at, _) | Capture::Listening(at, _) => Some(at),
            _ => None,
        }
    }

    /// One poll: whether the title gets no input, and the answer if there is one.
    fn step(&mut self, down: &Down, now: Instant) -> (bool, Option<(usize, Answer)>) {
        let up = down.keys.is_empty() && !down.pad;
        match *self {
            Capture::Idle => (false, None),
            Capture::Release(since) => {
                if up || now.duration_since(since) >= RELEASE {
                    *self = Capture::Idle;
                }
                (true, None)
            }
            Capture::Armed(at, _) | Capture::Listening(at, _) if !down.focused => {
                *self = Capture::Idle;
                (true, Some((at, Answer::Cancel)))
            }
            Capture::Armed(at, since) => {
                if up {
                    *self = Capture::Listening(at, now);
                } else if now.duration_since(since) >= RELEASE {
                    *self = Capture::Idle;
                    return (true, Some((at, Answer::Cancel)));
                }
                (true, None)
            }
            // The F10 menu's key keeps its use.
            Capture::Listening(at, _) if down.keys.contains(&F10) => {
                *self = Capture::Idle;
                (false, Some((at, Answer::Cancel)))
            }
            Capture::Listening(at, since) => {
                let modifier = |k: u8| matches!(k, 0x10..=0x12 | 0xA0..=0xA5);
                let key = down
                    .mouse
                    .or_else(|| down.keys.iter().copied().find(|&k| !modifier(k)))
                    .or_else(|| down.keys.first().copied());
                let answer = match key {
                    _ if down.pad || now.duration_since(since) >= LISTEN => Answer::Cancel,
                    Some(ESCAPE) => Answer::Cancel,
                    Some(DELETE) => Answer::Remove,
                    Some(key) => Answer::Key(key),
                    None => return (true, None),
                };
                *self = Capture::Release(now);
                (true, Some((at, answer)))
            }
        }
    }
}

/// The tab's share of a poll of the input: true if the title is to get none from it.
pub(crate) fn input(pad_buttons: u32, keys: &[u8]) -> bool {
    let mut capture = CAPTURE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(*capture, Capture::Idle) {
        return false;
    }
    let listening = matches!(*capture, Capture::Listening(..));
    // A click from before the wait is no answer.
    let mouse = if capture.waiting().is_some() { mouse::take_rebind_mouse_vk().filter(|_| listening) } else { None };
    let down = Down { keys, mouse, pad: pad_buttons != 0, focused: focused() };
    let (blocked, answer) = capture.step(&down, Instant::now());
    drop(capture);
    if let Some((at, answer)) = answer {
        mouse::set_capturing_rebind(false);
        let key = LIST[at].key;
        match answer {
            Answer::Key(vk) => {
                let vk = mouse::same_key(vk);
                for (other, keys) in exchanged(at, vk, mouse::binding_vks) {
                    let names: Vec<_> = keys.into_iter().map(mouse::key_name).collect();
                    let text = if names.is_empty() { "none".to_owned() } else { names.join(", ") };
                    kept(other, mouse::set_binding(other, &text).map(|_| ()));
                }
                kept(key, mouse::set_binding(key, &text_for(key, Some(vk))).map(|_| ()));
            }
            Answer::Remove => kept(key, mouse::set_binding(key, &text_for(key, None)).map(|_| ())),
            Answer::Cancel => {}
        }
        super::changed_elsewhere();
    }
    blocked
}

/// The foreground window is one of ours.
fn focused() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain queries; a null window gives process 0.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_list_is_the_files_whole_and_once() {
        let listed: HashSet<_> = LIST.iter().map(|a| a.key).collect();
        assert_eq!(listed.len(), LIST.len());
        let file: HashSet<_> = mouse::binding_keys().collect();
        assert_eq!(listed, file);
        assert!(super::super::widgets::LABEL + 2 * ((FIRST + ACTIONS + LIST.len()) as u32) < super::super::widgets::LABEL + super::super::widgets::GENERATION_BIT);
    }

    fn down(keys: &[u8]) -> Down<'_> {
        Down { keys, mouse: None, pad: false, focused: true }
    }

    fn listening() -> (Capture, Instant) {
        let now = Instant::now();
        let mut c = Capture::Idle;
        c.start(4, now);
        // The key that chose the row is no answer.
        assert_eq!(c.step(&down(&[0x27]), now), (true, None));
        assert_eq!(c.step(&down(&[]), now), (true, None));
        assert_eq!(c.waiting(), Some(4));
        (c, now)
    }

    #[test]
    fn the_next_key_answers_and_the_title_never_sees_it() {
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[b'K']), now), (true, Some((4, Answer::Key(b'K')))));
        assert_eq!(c.step(&down(&[b'K']), now), (true, None));
        assert_eq!(c.step(&down(&[]), now), (true, None));
        assert_eq!(c.step(&down(&[b'K']), now), (false, None));
    }

    #[test]
    fn a_mouse_button_answers_and_a_modifier_only_alone() {
        let (mut c, now) = listening();
        assert_eq!(c.step(&Down { mouse: Some(5), ..down(&[]) }, now).1, Some((4, Answer::Key(5))));
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[0xA0, b'K']), now).1, Some((4, Answer::Key(b'K'))));
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[0xA0]), now).1, Some((4, Answer::Key(0xA0))));
    }

    #[test]
    fn the_wait_ends_without_a_change() {
        for (keys, pad, focused, after) in [
            (&[ESCAPE][..], false, true, 0),
            (&[], true, true, 0),
            (&[], false, false, 0),
            (&[], false, true, 10),
            (&[F10], false, true, 0),
        ] {
            let (mut c, now) = listening();
            let answer = c.step(&Down { keys, mouse: None, pad, focused }, now + Duration::from_secs(after)).1;
            assert_eq!(answer, Some((4, Answer::Cancel)), "{keys:?} {pad} {focused} {after}");
            assert_eq!(c.waiting(), None);
        }
        let (mut c, now) = listening();
        assert_eq!(c.step(&down(&[DELETE]), now).1, Some((4, Answer::Remove)));
        // A key stuck down does not hold the title's input for ever.
        assert!(c.step(&down(&[DELETE]), now + RELEASE).0);
        assert!(!c.step(&down(&[DELETE]), now + RELEASE).0);
    }

    #[test]
    fn escape_always_opens_the_pause_menu() {
        assert_eq!(text_for("menu", Some(b'O')), "Esc, O");
        assert_eq!(text_for("menu", None), "Esc");
        assert_eq!(text_for("sprint", Some(0x20)), "Space");
        assert_eq!(text_for("sprint", None), "none");
    }

    #[test]
    fn a_shared_key_names_the_other_action_of_the_same_place() {
        let at = |key: &str| LIST.iter().position(|a| a.key == key).unwrap();
        let vks = |key: &str| match key {
            "crouch" | "confirm" | "horn" => vec![b'G'],
            "walk" => vec![b'1'],
            _ => vec![],
        };
        let names = |key: &str| shared(at(key), vks).iter().map(|a| a.key).collect::<Vec<_>>();
        assert_eq!(names("crouch"), ["confirm"]);
        assert!(names("horn").is_empty());
        assert_eq!(names("walk"), ["dpad_up"]);
        // A weapon's digit is no longer the cross's in play.
        let vks = |key: &str| if key == "weapon_1" { vec![b'1'] } else { vec![] };
        assert!(shared(at("weapon_1"), vks).is_empty());
    }

    #[test]
    fn a_key_taken_from_another_action_gives_it_the_old_one() {
        let at = |key: &str| LIST.iter().position(|a| a.key == key).unwrap();
        let classic = mouse::preset_vks(Profile::Classic);
        // Z for W, as on a French keyboard: the brake that was on Z does not come with the gas.
        assert_eq!(exchanged(at("move_up"), b'Z', &classic), [("aim_key", vec![b'W'])]);
        // Only that one of its keys.
        assert_eq!(
            exchanged(at("move_left"), b'Q', &classic),
            [("cover", vec![b'A', 0x04]), ("radio_wheel", vec![b'A'])]
        );
        assert!(exchanged(at("move_up"), b'W', &classic).is_empty());
        assert!(exchanged(at("move_up"), 0x60, &classic).is_empty());
    }

    #[test]
    fn the_classic_layout_shares_no_key() {
        let classic = mouse::preset_vks(Profile::Classic);
        for (i, action) in LIST.iter().enumerate() {
            let others: Vec<_> = shared(i, &classic).iter().map(|a| a.key).collect();
            assert!(others.is_empty(), "{} and {others:?}", action.key);
        }
    }
}
