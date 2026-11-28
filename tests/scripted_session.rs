//! Optional scripted desktop session without a window.
//!
//! The session drives the same `Desktop` app as the native window with keyboard, mouse, and
//! timing commands, saves guest frames as PNG files, and checks pixels. Set
//! `DOSA_SCRIPT_GENERATED=1` to run a built-in script against a generated archive, or set
//! `DOSA_SCRIPT` to a script file and optionally `DOSA_SCRIPT_ARCHIVE` to a ZIP mounted as a
//! session copy on C:. `DOSA_SCRIPT_OUT` selects the screenshot directory.
//! `DOSA_SCRIPT_FOLLOW=1` keeps reading lines appended to the script until `quit`. The guest
//! advances only through commands, so a tester can inspect frames between steps.

use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dosa::display::Desktop;
use dosa::shell::Shell;
use dosa_desktop::{App, Input, Key, MenuAction, MountKind, PointerEvent, Speed};

const GENERATED_SCRIPT: &str = "\
type SCRIPTED
key enter
wait-size 320x200 600
expect-rgb 0 0 000000
press space
release space
tick 10
expect-rgb 0 0 00aaaa
expect-rgb 1 0 000000
move 100 100
click
tick 10
expect-rgb 1 0 aa0000
shot final
";

fn main() -> Result<(), Box<dyn Error>> {
    let generated;
    let (script, archive) = if let Some(path) = std::env::var_os("DOSA_SCRIPT") {
        (
            Some(PathBuf::from(path)),
            std::env::var_os("DOSA_SCRIPT_ARCHIVE").map(PathBuf::from),
        )
    } else if std::env::var_os("DOSA_SCRIPT_GENERATED").is_some() {
        generated = tempfile::tempdir()?;
        let archive = generated.path().join("scripted fixture.zip");
        generate_archive(&archive)?;
        (None, Some(archive))
    } else {
        println!("scripted session skipped; set DOSA_SCRIPT_GENERATED or DOSA_SCRIPT to enable it");
        return Ok(());
    };
    let out_dir = match std::env::var_os("DOSA_SCRIPT_OUT") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::temp_dir().join("dosa-scripted-session"),
    };
    std::fs::create_dir_all(&out_dir)?;

    let mut session = Session::new(out_dir);
    if let Some(archive) = archive {
        session.desktop.menu_action(MenuAction::Mount {
            drive: 'C',
            source: archive,
            kind: MountKind::SessionZip,
        });
        let status = session.desktop.menu().status;
        if status != "Mounted C:" {
            return Err(format!("mount failed: {status}").into());
        }
        session.run_line("type C:")?;
        session.run_line("key enter")?;
    }
    match script {
        None => {
            for line in GENERATED_SCRIPT.lines() {
                session.run_line(line)?;
            }
            check_follow(&mut session)?;
        }
        Some(path) if std::env::var_os("DOSA_SCRIPT_FOLLOW").is_some() => {
            session.follow(&path)?;
        }
        Some(path) => {
            for line in std::fs::read_to_string(path)?.lines() {
                if !session.run_line(line)? {
                    break;
                }
            }
        }
    }
    println!("scripted session passed: {} commands", session.commands);
    Ok(())
}

/// Check that follow mode waits for complete lines and keeps a failure until `quit`.
fn check_follow(session: &mut Session) -> Result<(), Box<dyn Error>> {
    let (mut consumed, mut failure, mut log) = (0, None, Vec::new());
    let partial = "tick 1\nexpect-rgb 0 0";
    assert!(!session.follow_complete_lines(partial, &mut consumed, &mut log, &mut failure)?);
    assert_eq!(consumed, "tick 1\n".len(), "a partial command was consumed");
    assert!(failure.is_none(), "a partial command ran");
    let complete = "tick 1\nexpect-rgb 0 0 123456\nquit\n";
    assert!(session.follow_complete_lines(complete, &mut consumed, &mut log, &mut failure)?);
    assert!(
        failure.is_some_and(|failure| failure.starts_with("expect-rgb 0 0 123456")),
        "a failed follow command was not kept"
    );
    Ok(())
}

struct Session {
    desktop: Desktop,
    out_dir: PathBuf,
    buttons: u8,
    commands: usize,
}

impl Session {
    fn new(out_dir: PathBuf) -> Self {
        Self {
            desktop: Desktop::new(Shell::new(), None),
            out_dir,
            buttons: 0,
            commands: 0,
        }
    }

    /// Run commands appended to `path` until `quit`. The guest advances only through commands.
    /// Any failed command fails the session after `quit`, leaving the guest available until then.
    fn follow(&mut self, path: &Path) -> Result<(), Box<dyn Error>> {
        let mut log = File::create(self.out_dir.join("session.log"))?;
        let mut consumed = 0;
        let mut failure = None;
        loop {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if self.follow_complete_lines(&text, &mut consumed, &mut log, &mut failure)? {
                return failure.map_or(Ok(()), |failure| Err(failure.into()));
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    /// Run the newline-terminated commands after byte `consumed` and leave a partial line
    /// pending. Returns true after `quit`. Records the first failed command in `failure`.
    fn follow_complete_lines(
        &mut self,
        text: &str,
        consumed: &mut usize,
        log: &mut impl Write,
        failure: &mut Option<String>,
    ) -> Result<bool, Box<dyn Error>> {
        let Some(end) = text.get(*consumed..).and_then(|rest| rest.rfind('\n')) else {
            return Ok(false);
        };
        let complete = &text[*consumed..=*consumed + end];
        *consumed += end + 1;
        for line in complete.lines() {
            match self.run_line(line) {
                Ok(running) => {
                    writeln!(log, "ok {line}")?;
                    if !running {
                        return Ok(true);
                    }
                }
                Err(error) => {
                    writeln!(log, "error {line}: {error}")?;
                    failure.get_or_insert_with(|| format!("{line}: {error}"));
                }
            }
        }
        Ok(false)
    }

    /// Run one command. Returns false for `quit`.
    fn run_line(&mut self, line: &str) -> Result<bool, Box<dyn Error>> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return Ok(true);
        }
        self.commands += 1;
        let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
        let args: Vec<&str> = rest.split_whitespace().collect();
        match (command, args.as_slice()) {
            ("tick", [count]) => self.ticks(count.parse()?),
            ("key", names) => {
                for name in names {
                    self.press(parse_key(name)?, 3);
                }
            }
            ("hold", [name, ticks]) => self.press(parse_key(name)?, ticks.parse()?),
            ("press" | "release", names) if !names.is_empty() => {
                for name in names {
                    let event = key_event(parse_key(name)?, command == "press");
                    self.desktop.input(event);
                }
                self.ticks(2);
            }
            ("type", _) => {
                for character in rest.chars() {
                    self.press(
                        (
                            Key::Character(character),
                            scan_code(Key::Character(character)),
                        ),
                        2,
                    );
                }
            }
            ("move", [x, y]) => {
                let frame = self.desktop.frame();
                let scale = |value: &str, size: u32| -> Result<u16, Box<dyn Error>> {
                    let value: f32 = value.parse()?;
                    Ok(((value + 0.5) / size as f32 * 65535.0).clamp(0.0, 65535.0) as u16)
                };
                let event = PointerEvent::Moved {
                    x: scale(x, frame.width)?,
                    y: scale(y, frame.height)?,
                };
                self.desktop.pointer(event);
                self.ticks(3);
            }
            ("down" | "up", [button]) => {
                let bit = button_bit(button)?;
                if command == "down" {
                    self.buttons |= bit;
                } else {
                    self.buttons &= !bit;
                }
                self.buttons(self.buttons);
            }
            ("click", buttons) => {
                let bit = button_bit(buttons.first().unwrap_or(&"l"))?;
                self.buttons(self.buttons | bit);
                self.buttons(self.buttons);
            }
            ("shot", [name]) => self.screenshot(&self.out_dir.join(format!("{name}.png")))?,
            ("wait-size", [size, limit]) => {
                let (width, height) = size.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                let size = (width.parse::<u32>()?, height.parse::<u32>()?);
                let limit: usize = limit.parse()?;
                let mut ticks = 0;
                while self.size() != size {
                    if ticks == limit {
                        return Err(
                            format!("frame stayed {:?}, expected {size:?}", self.size()).into()
                        );
                    }
                    self.desktop.tick();
                    ticks += 1;
                }
            }
            ("expect-rgb", [x, y, rgb]) => {
                let expected = u32::from_str_radix(rgb, 16)?;
                let actual = self.rgb(x.parse()?, y.parse()?)?;
                if actual != expected {
                    return Err(
                        format!("pixel {x},{y} is {actual:06x}, expected {expected:06x}").into(),
                    );
                }
            }
            ("save" | "load", [name]) => {
                let path = self.out_dir.join(format!("{name}.state"));
                self.desktop.menu_action(if command == "save" {
                    MenuAction::SaveGuestState(path)
                } else {
                    MenuAction::LoadGuestState(path)
                });
                let expected = if command == "save" {
                    "State saved"
                } else {
                    "State loaded"
                };
                let status = self.desktop.menu().status;
                if status != expected {
                    return Err(format!("{command} {name}: {status}").into());
                }
            }
            ("speed", [name]) => {
                let speed = match *name {
                    "slow" => Speed::Slow,
                    "normal" => Speed::Normal,
                    "fast" => Speed::Fast,
                    "maximum" => Speed::Maximum,
                    _ => return Err(format!("unknown speed {name:?}").into()),
                };
                self.desktop.menu_action(MenuAction::SetSpeed(speed));
            }
            ("quit", []) => return Ok(false),
            _ => return Err(format!("unknown script command {line:?}").into()),
        }
        Ok(true)
    }

    fn ticks(&mut self, count: usize) {
        for _ in 0..count {
            self.desktop.tick();
        }
    }

    fn press(&mut self, key: (Key, u8), hold: usize) {
        self.desktop.input(key_event(key, true));
        self.ticks(hold);
        self.desktop.input(key_event(key, false));
        self.ticks(2);
    }

    fn buttons(&mut self, mask: u8) {
        self.desktop.pointer(PointerEvent::Buttons { mask });
        self.ticks(4);
    }

    fn size(&self) -> (u32, u32) {
        let frame = self.desktop.frame();
        (frame.width, frame.height)
    }

    fn rgb(&self, x: u32, y: u32) -> Result<u32, Box<dyn Error>> {
        let frame = self.desktop.frame();
        if x >= frame.width || y >= frame.height {
            return Err(
                format!("pixel {x},{y} is outside {}x{}", frame.width, frame.height).into(),
            );
        }
        let offset = ((y * frame.width + x) * 4) as usize;
        let [r, g, b, _] = frame.rgba[offset..offset + 4] else {
            unreachable!()
        };
        Ok(u32::from_be_bytes([0, r, g, b]))
    }

    fn screenshot(&self, path: &Path) -> Result<(), Box<dyn Error>> {
        let frame = self.desktop.frame();
        let mut encoder = png::Encoder::new(
            std::io::BufWriter::new(File::create(path)?),
            frame.width,
            frame.height,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(frame.rgba)?;
        Ok(())
    }
}

fn button_bit(name: &str) -> Result<u8, Box<dyn Error>> {
    match name {
        "l" => Ok(1),
        "r" => Ok(2),
        "m" => Ok(4),
        _ => Err(format!("unknown mouse button {name:?}").into()),
    }
}

/// Return the key and its XT make code. Modifiers have no `Key` and use only the scan code.
fn parse_key(name: &str) -> Result<(Key, u8), Box<dyn Error>> {
    let lower = name.to_ascii_lowercase();
    let modifier = match lower.as_str() {
        "alt" => Some(0x38),
        "ctrl" => Some(0x1d),
        "shift" => Some(0x2a),
        _ => None,
    };
    if let Some(scan) = modifier {
        return Ok((Key::Other, scan));
    }
    let key = match lower.as_str() {
        "enter" => Key::Enter,
        "esc" | "escape" => Key::Escape,
        "bs" | "backspace" => Key::Backspace,
        "tab" => Key::Tab,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pgup" => Key::PageUp,
        "pgdn" => Key::PageDown,
        "ins" => Key::Insert,
        "del" => Key::Delete,
        "space" => Key::Character(' '),
        _ if lower.len() > 1 && lower.starts_with('f') => Key::Function(lower[1..].parse()?),
        _ if lower.chars().count() == 1 => Key::Character(lower.chars().next().unwrap()),
        _ => return Err(format!("unknown key {name:?}").into()),
    };
    Ok((key, scan_code(key)))
}

fn key_event((key, scan_code): (Key, u8), pressed: bool) -> Input {
    let text = match key {
        Key::Character(character) if pressed => Some(character.to_string()),
        _ => None,
    };
    Input {
        scan_code,
        key,
        pressed,
        text,
        modifiers: Default::default(),
    }
}

/// XT set-1 make codes for a US keyboard layout.
fn scan_code(key: Key) -> u8 {
    const ROWS: [(&str, u8); 4] = [
        ("1234567890-=", 0x02),
        ("qwertyuiop[]", 0x10),
        ("asdfghjkl;'`", 0x1e),
        ("zxcvbnm,./", 0x2c),
    ];
    match key {
        Key::Escape => 0x01,
        Key::Backspace => 0x0e,
        Key::Tab => 0x0f,
        Key::Enter => 0x1c,
        Key::Home => 0x47,
        Key::Up => 0x48,
        Key::PageUp => 0x49,
        Key::Left => 0x4b,
        Key::Right => 0x4d,
        Key::End => 0x4f,
        Key::Down => 0x50,
        Key::PageDown => 0x51,
        Key::Insert => 0x52,
        Key::Delete => 0x53,
        Key::Function(number @ 1..=10) => 0x3a + number,
        Key::Function(11) => 0x57,
        Key::Function(12) => 0x58,
        Key::Character(' ') => 0x39,
        Key::Character('\\') => 0x2b,
        Key::Character(character) => {
            let character = character.to_ascii_lowercase();
            ROWS.iter()
                .find_map(|(row, base)| row.find(character).map(|index| base + index as u8))
                .unwrap_or(0)
        }
        _ => 0,
    }
}

fn generate_archive(path: &Path) -> Result<(), Box<dyn Error>> {
    let guest = [
        0xb8, 0x13, 0x00, 0xcd, 0x10, // INT 10h, set VGA mode 13h
        0x31, 0xc0, 0xcd, 0x33, // INT 33h, reset the mouse driver
        0xb8, 0x00, 0xa0, 0x8e, 0xc0, // MOV ES,A000h
        0xb4, 0x00, 0xcd, 0x16, // INT 16h, wait for input
        0x26, 0xc6, 0x06, 0, 0, 3, // MOV BYTE [ES:0],3
        0xb8, 0x03, 0x00, 0xcd, 0x33, // INT 33h, read buttons
        0xf6, 0xc3, 0x01, 0x74, 0xf6, // Loop until the left button is down
        0x26, 0xc6, 0x06, 1, 0, 4, // MOV BYTE [ES:1],4
        0xeb, 0xfe, // JMP $ to retain the graphics frame
    ];
    let mut archive = zip::ZipWriter::new(File::create(path)?);
    archive.start_file("SCRIPTED.COM", zip::write::SimpleFileOptions::default())?;
    archive.write_all(&guest)?;
    archive.finish()?;
    Ok(())
}
