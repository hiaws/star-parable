//! Turns a telemetry message into facts.
//!
//! The field numbers come from TelemetryStreamResponse in CIG's Star Citizen
//! SDK 5.0.4 (api.proto and types.proto). A game patch can change them.

use crate::facts::{Kind, Value};

/// How to read a field.
enum Read {
    Number,
    Percent,                        // a share from 0 to 1
    Gauge,                          // a message with the current value and the maximum, as percent
    YesNo,                          // off and zero are not sent
    Words(&'static [&'static str]), // value 1, 2, 3... Empty: not used
    Text,
    Present,              // whether the message is there at all
    Places,               // a list of names, outermost first
    Countermeasures(u64), // charges left in all pods of this type
}

struct Field {
    name: &'static str,
    path: &'static [u64], // the field numbers from the outside in
    read: Read,
    optional: bool, // if it is missing, it is unknown. Others are zero then
    about: &'static str,
}

const fn field(name: &'static str, path: &'static [u64], read: Read, about: &'static str) -> Field {
    Field { name, path, read, optional: false, about }
}

const fn optional(name: &'static str, path: &'static [u64], read: Read, about: &'static str) -> Field {
    Field { name, path, read, optional: true, about }
}

const DEPLOYED: Read = Read::Words(&["retracted", "deploying", "deployed", "retracting"]);
const WARNING: Read = Read::Words(&["ok", "off", "minor", "minor", "major", "major"]);
const SEAT_MODES: Read = Read::Words(&[
    "inactive", "flight", "combat", "turret", "missile", "scanning", "mining", "quantum", "refuel", "",
    "salvage",
]);

const FIELDS: &[Field] = &[
    // You
    field("health", &[6, 1, 1], Read::Gauge, "Your health in percent"),
    field("oxygen", &[6, 1, 2], Read::Gauge, "Oxygen in your blood in percent"),
    field("food", &[6, 1, 3], Read::Gauge, "How well fed you are in percent. 0 is starving"),
    field("water", &[6, 1, 4], Read::Gauge, "How hydrated you are in percent"),
    field("body_temperature", &[6, 1, 5, 1], Read::Number, "In degrees Celsius"),
    field("heart_rate", &[6, 1, 7], Read::Number, "Beats per minute"),
    field("gravity", &[6, 1, 8], Read::Number, "In g. 1 is normal on Earth"),
    field("pressure", &[6, 1, 9], Read::Number, "Air pressure around you in atmospheres"),
    field("intoxication", &[6, 1, 10], Read::Number, "0 is sober, 1 mild, 2 intoxicated, 3 overdosed"),
    field("movement", &[6, 2, 1], Read::Words(&["on_foot", "eva", "seated"]), "How you move"),
    field("role", &[6, 2, 2], Read::Words(&["pilot", "gunner", "crew"]), "Your job while seated"),
    field("seat_mode", &[6, 2, 5], SEAT_MODES, "The mode of your seat"),
    field("money", &[6, 2, 4], Read::Number, "Your balance in aUEC"),
    field("crime_stat", &[6, 2, 8], Read::Number, "Your CrimeStat where you are. 0 is none"),
    // Around you
    field("breathable", &[6, 3, 3], Read::YesNo, "Whether you can breathe the air without a helmet"),
    field("outside_temperature", &[6, 3, 1], Read::Number, "Around you, in degrees Celsius"),
    field("radiation", &[6, 3, 2], Read::Number, "How much radiation there is around you"),
    field("armistice", &[6, 2, 6, 3], Read::YesNo, "Whether you are in an armistice zone"),
    field("jurisdiction", &[6, 2, 6, 2, 2], Read::Text, "Whose law applies. Unknown where there is none"),
    field(
        "location",
        &[6, 2, 6, 1, 2],
        Read::Places,
        "Where you are, for example `Stanton > Hurston > Lorville`",
    ),
    field(
        "location_id",
        &[6, 2, 6, 1, 1],
        Read::Places,
        "The same with the names that the game uses inside, which are the same in every language, such as \
         `NyxSolarSystem > NyxStar`",
    ),
    // Your vehicle
    field(
        "in_vehicle",
        &[3],
        Read::Present,
        "Whether you control a vehicle. All facts below are unknown if not",
    ),
    field("vehicle", &[3, 2, 1], Read::Text, "The name of the vehicle"),
    field("vehicle_type", &[3, 2, 4], Read::Words(&["ship", "ground", "gravlev", "boat"]), "What it is"),
    optional("hull", &[3, 2, 11], Read::Percent, "Health of the vehicle and its parts in percent"),
    field("shields", &[3, 2, 10, 1], Read::Percent, "All shields together in percent"),
    field(
        "fuel",
        &[3, 2, 8, 3, 2],
        Read::Percent,
        "Hydrogen fuel in percent. Unknown while the vehicle is off, and in seats without its instruments",
    ),
    optional("quantum_fuel", QUANTUM_FUEL, Read::Percent, "Quantum fuel in percent"),
    field("speed", &[3, 2, 8, 3, 1], Read::Number, "In meters per second"),
    optional("altitude", &[3, 2, 8, 3, 6], Read::Number, "Meters above sea level. Unknown away from planets"),
    field(
        "ground_distance",
        &[3, 2, 8, 3, 7],
        Read::Number,
        "Meters to the ground below you. Unknown in space",
    ),
    field("climb", &[3, 2, 8, 3, 8], Read::Number, "Meters per second up. Below 0 you are sinking"),
    field("air_density", &[3, 2, 8, 3, 9], Read::Number, "Around the vehicle, in kg/m³. 0 in space"),
    field("heading", &[3, 2, 8, 3, 10], Read::Number, "Compass heading from 0 to 360"),
    field("g_force", &[3, 2, 8, 3, 4, 1], Read::Number, "In g"),
    field("boost", &[3, 2, 8, 3, 5, 3], Read::Percent, "Boost left in percent"),
    field("boosting", &[3, 2, 8, 3, 5, 1], Read::YesNo, "Whether you boost"),
    field("boost_critical", &[3, 2, 8, 3, 5, 4], Read::YesNo, "Whether the boost ran out and must recover"),
    field("landed", &[3, 2, 8, 1, 1], Read::YesNo, "Whether the vehicle stands on something"),
    optional("gear", &[3, 2, 8, 1, 2], DEPLOYED, "The landing gear"),
    optional("vtol", &[3, 2, 8, 1, 3], DEPLOYED, "The VTOL thrusters"),
    field("coupled", &[3, 2, 8, 2, 1, 2], Read::YesNo, "Whether flight is coupled"),
    field("g_safe", &[3, 2, 8, 2, 4, 2], Read::YesNo, "Whether G-Safe is on"),
    field("cruise", &[3, 2, 8, 2, 5, 2], Read::YesNo, "Whether cruise control is on"),
    field("speed_limiter", &[3, 2, 8, 2, 7, 2], Read::YesNo, "Whether the speed limiter is on"),
    field("lights", &[3, 2, 5], Read::YesNo, "Whether the outside lights are on"),
    field("doors", &[3, 2, 6, 1], Read::Words(&["open", "closed"]), "The doors of the vehicle"),
    field("door_lock", &[3, 2, 6, 2], Read::Words(&["unlocked", "locked"]), "Their locks"),
    field("master_mode", &[3, 2, 12, 1], Read::Words(&["nav", "scm", "stealth"]), "The master mode"),
    field("mode_ready", &[3, 2, 12, 2], Read::YesNo, "No while the master mode still changes"),
    field(
        "quantum",
        &[3, 2, 13, 1],
        Read::Words(&["off", "idle", "aligning", "traveling", "cooldown"]),
        "What the quantum drive does",
    ),
    field("quantum_target", &[3, 2, 13, 4, 2], Read::Text, "Where the quantum jump goes"),
    optional("quantum_eta", &[3, 2, 13, 5], Read::Number, "Seconds left of the quantum jump"),
    optional("quantum_distance", &[3, 2, 13, 6], Read::Number, "Meters left of the quantum jump"),
    field("decoys", &[4, 5], Read::Countermeasures(1), "Decoys left"),
    field("noise", &[4, 5], Read::Countermeasures(2), "Noise charges left"),
    field("stick_shaker", &[7, 5], Read::Percent, "How much the stick shakes before a stall, in percent"),
    // Its switches and warning lights
    field("power.plants", &[3, 2, 9, 1], Read::YesNo, "Whether the power plants are on"),
    field("power.engines", &[3, 2, 9, 2], Read::YesNo, "Whether the engines are on"),
    field("power.weapons", &[3, 2, 9, 3], Read::YesNo, "Whether the weapons are on"),
    field("power.coolers", &[3, 2, 9, 4], Read::YesNo, "Whether the coolers are on"),
    field("power.life_support", &[3, 2, 9, 5], Read::YesNo, "Whether life support is on"),
    field("power.gravity", &[3, 2, 9, 6], Read::YesNo, "Whether the gravity generators are on"),
    field("power.sensors", &[3, 2, 9, 7], Read::YesNo, "Whether the radar is on"),
    field("power.shields", &[3, 2, 9, 8], Read::YesNo, "Whether the shield generators are on"),
    field("warning.power", &[3, 2, 7, 1], WARNING, "Warning light for power"),
    field("warning.weapons", &[3, 2, 7, 2], WARNING, "Warning light for weapons"),
    field("warning.thrusters", &[3, 2, 7, 3], WARNING, "Warning light for thrusters"),
    field("warning.shields", &[3, 2, 7, 4], WARNING, "Warning light for shields"),
    field("warning.cooling", &[3, 2, 7, 5], WARNING, "Warning light for cooling"),
    field("warning.quantum", &[3, 2, 7, 6], WARNING, "Warning light for the quantum drive"),
    field("warning.radar", &[3, 2, 7, 7], WARNING, "Warning light for the radar"),
    field("warning.proximity", &[3, 2, 7, 8], WARNING, "Warning light for something close"),
    field("warning.hit", &[3, 2, 7, 9], WARNING, "Warning light for a hit"),
    field("warning.missile", &[3, 2, 7, 10], WARNING, "Warning light for an incoming missile"),
    // The game
    field("game_state", &[9, 1], Read::Words(&["menu", "loading", "playing"]), "What the game does"),
    field("menu_open", &[9, 2], Read::YesNo, "Whether the pause menu is open"),
    field("game_mode", &[9, 3], Read::Text, "For example `SC_Default`"),
    field(
        "fps",
        &[9, 5, 1],
        Read::Number,
        "Frames per second. Only with the debug info of the game on, like the next three",
    ),
    field("ping", &[9, 5, 7, 1], Read::Number, "Time to the server and back in milliseconds"),
    field("packet_loss", &[9, 5, 7, 2], Read::Number, "Lost data in percent"),
    field("server_fps", &[9, 5, 8, 1], Read::Number, "Frames per second of the server"),
];

const CHARACTER: &[u64] = &[6];
const QUANTUM_FUEL: &[u64] = &[3, 2, 8, 3, 3];
const PLAYER_NAME: &[u64] = &[6, 2, 9];
const EVENT: &[u64] = &[5, 1, 1];
const POD: &[u64] = &[4, 5];
const POD_TYPE: &[u64] = &[4, 5, 1];
const POD_AMOUNT: &[u64] = &[4, 5, 2];

/// Things that happen, by their number.
pub const EVENTS: [(u64, &str); 6] =
    [(1, "spawn"), (2, "dead"), (3, "enter_seat"), (4, "leave_seat"), (5, "respawn"), (6, "downed")];

/// The facts that telemetry gives: name, kind, and what it means.
pub fn facts() -> Vec<(&'static str, Kind, &'static str)> {
    FIELDS.iter().map(|field| (field.name, field.kind(), field.about)).collect()
}

/// What one message says.
#[derive(Debug, PartialEq)]
pub struct Frame {
    pub facts: Vec<(&'static str, Option<Value>)>, // all of them. None for unknown
    pub events: Vec<u64>,
    pub player: String,  // empty while it is not known
    pub character: bool, // whether there is one
}

/// A value in the message, or the start of a message inside it.
enum Raw<'a> {
    Integer(u64),
    Float(f64),
    Bytes(&'a [u8]),
    Message,
}

/// Every value that we know, with its path, in the order of the message.
type Found<'a> = Vec<(Vec<u64>, Raw<'a>)>;

/// None if the message is malformed.
pub fn decode(message: &[u8]) -> Option<Frame> {
    let mut found = Vec::new();
    walk(message, &mut Vec::new(), &mut found)?;
    let character = has(&found, CHARACTER);
    let mut facts: Vec<_> = FIELDS.iter().map(|field| (field.name, field.value(&found))).collect();
    if character {
        // Better one warning too many: without word on the air, it is bad.
        let air = facts.iter_mut().find(|fact| fact.0 == "breathable" && fact.1.is_none());
        air.into_iter().for_each(|fact| fact.1 = Some(Value::YesNo(false)));
    }
    // Without its instruments, such as in the captain's seat of an Idris or while it is off, a
    // vehicle reports no hydrogen at all and leaves out the quantum fuel: that is not an empty tank.
    if !has(&found, QUANTUM_FUEL) {
        let empty = |fact: &&mut (&str, _)| fact.0 == "fuel" && fact.1 == Some(Value::Number(0.0));
        facts.iter_mut().find(empty).into_iter().for_each(|fact| fact.1 = None);
    }
    let events = all(&found, EVENT).filter_map(Raw::integer).collect();
    let player = all(&found, PLAYER_NAME).last().and_then(Raw::text).unwrap_or_default();
    Some(Frame { facts, events, player, character })
}

/// Whether there is more to read inside this path.
fn leads_on(path: &[u64]) -> bool {
    let others = [PLAYER_NAME, EVENT, POD_TYPE, POD_AMOUNT];
    let mut paths = FIELDS.iter().map(|field| field.path).chain(others);
    paths.any(|longer| longer.len() > path.len() && longer.starts_with(path))
        || FIELDS.iter().any(|field| matches!(field.read, Read::Gauge | Read::Present) && field.path == path)
}

/// Reads a Protocol Buffers message and everything inside it that we know.
fn walk<'a>(mut data: &'a [u8], path: &mut Vec<u64>, found: &mut Found<'a>) -> Option<()> {
    while !data.is_empty() {
        let key = varint(&mut data)?;
        path.push(key >> 3);
        match key & 7 {
            0 => found.push((path.clone(), Raw::Integer(varint(&mut data)?))),
            1 => {
                let value = f64::from_le_bytes(take(&mut data, 8)?.try_into().ok()?);
                found.push((path.clone(), Raw::Float(value)));
            }
            2 => {
                let length = usize::try_from(varint(&mut data)?).ok()?;
                let content = take(&mut data, length)?;
                if leads_on(path) {
                    found.push((path.clone(), Raw::Message));
                    walk(content, path, found)?;
                } else {
                    found.push((path.clone(), Raw::Bytes(content)));
                }
            }
            5 => {
                let value = f32::from_le_bytes(take(&mut data, 4)?.try_into().ok()?);
                found.push((path.clone(), Raw::Float(value as f64)));
            }
            _ => return None,
        }
        path.pop();
    }
    Some(())
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = take(data, 1)?[0];
        value |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(data: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    if count > data.len() {
        return None;
    }
    let (taken, rest) = data.split_at(count);
    *data = rest;
    Some(taken)
}

fn all<'a, 'b>(found: &'b Found<'a>, path: &'b [u64]) -> impl Iterator<Item = &'b Raw<'a>> {
    found.iter().filter(move |(at, _)| at == path).map(|(_, raw)| raw)
}

fn has(found: &Found, path: &[u64]) -> bool {
    all(found, path).next().is_some()
}

impl Raw<'_> {
    fn integer(&self) -> Option<u64> {
        match self {
            Raw::Integer(value) => Some(*value),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Raw::Integer(value) => Some(*value as i64 as f64),
            // The game sends the largest number there is for "none", such as no ground below.
            Raw::Float(value) => Some(*value).filter(|value| value.abs() < 1e30),
            _ => None,
        }
    }

    /// None if it is empty.
    fn text(&self) -> Option<String> {
        match self {
            Raw::Bytes(bytes) if !bytes.is_empty() => {
                Some(String::from_utf8_lossy(bytes).replace(char::is_control, " "))
            }
            _ => None,
        }
    }
}

impl Field {
    fn kind(&self) -> Kind {
        match &self.read {
            Read::Number | Read::Percent | Read::Gauge | Read::Countermeasures(_) => Kind::Number,
            Read::YesNo | Read::Present => Kind::YesNo,
            Read::Text | Read::Places => Kind::Text,
            Read::Words(words) => {
                let mut known: Vec<String> = Vec::new();
                for word in words.iter().filter(|word| !word.is_empty()) {
                    if !known.iter().any(|known| known == word) {
                        known.push(word.to_string());
                    }
                }
                Kind::Words(known)
            }
        }
    }

    /// None for unknown.
    fn value(&self, found: &Found) -> Option<Value> {
        let (_, parent) = self.path.split_last()?;
        // Zero is not sent. It means zero only if the message around it is there.
        let zero = || (!self.optional && has(found, parent)).then_some(0.0);
        let number = || all(found, self.path).last().map_or_else(zero, Raw::number);
        match &self.read {
            Read::Number => number().map(Value::Number),
            Read::Percent => number().map(|share| Value::Number(share * 100.0)),
            Read::YesNo => number().map(|number| Value::YesNo(number != 0.0)),
            Read::Present => Some(Value::YesNo(has(found, self.path))),
            Read::Words(words) => {
                let word = words.get((number()? as usize).checked_sub(1)?)?;
                (!word.is_empty()).then(|| Value::Text(word.to_string()))
            }
            Read::Text => all(found, self.path).last()?.text().map(Value::Text),
            Read::Places => {
                let places: Vec<String> = all(found, self.path).filter_map(Raw::text).collect();
                (!places.is_empty()).then(|| Value::Text(places.join(" > ")))
            }
            Read::Gauge => {
                let part = |number| {
                    let path = [self.path, &[number]].concat();
                    let value = all(found, &path).last().and_then(Raw::number);
                    value.unwrap_or(0.0)
                };
                let (current, max) = (part(1), part(2));
                (has(found, self.path) && max > 0.0).then_some(Value::Number(current / max * 100.0))
            }
            Read::Countermeasures(wanted) => {
                let (mut kind, mut total) = (0, None);
                for (path, raw) in found {
                    if path == POD {
                        kind = 0;
                    } else if path == POD_TYPE {
                        kind = raw.integer()?;
                        if kind == *wanted {
                            total.get_or_insert(0);
                        }
                    } else if path == POD_AMOUNT && kind == *wanted {
                        total = Some(total.unwrap_or(0) + raw.integer()?);
                    }
                }
                total.map(|total| Value::Number(total as f64))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field that holds bytes or another message.
    fn field(number: u8, content: &[u8]) -> Vec<u8> {
        [&[number << 3 | 2, content.len() as u8], content].concat()
    }

    fn float(number: u8, value: f32) -> Vec<u8> {
        [&[number << 3 | 5][..], &value.to_le_bytes()].concat()
    }

    fn get(message: &[u8], name: &str) -> Option<Value> {
        let facts = decode(message).unwrap().facts;
        facts.into_iter().find(|fact| fact.0 == name).unwrap().1
    }

    fn text(text: &str) -> Option<Value> {
        Some(Value::Text(text.into()))
    }

    #[test]
    fn reads_the_player() {
        let oxygen = [float(1, 0.25), float(2, 0.5)].concat();
        let vitals = [field(1, &float(1, 5.0)), field(2, &oxygen), vec![0x50, 2]].concat();
        let place = |name: &[u8]| field(1, &[field(1, b"id"), field(2, name)].concat());
        let location = [place(b"Nyx"), place(b"Station")].concat();
        let state = [vec![0x08, 2, 0x20, 0x96, 0x01], field(6, &location), field(9, b"Me")].concat();
        let actor = [field(1, &vitals), field(2, &state), field(3, &[0x18, 1])].concat();
        let events = [field(1, &[0x08, 6]), field(1, &[0x08, 2])].concat();
        let message = [field(1, &[0x08, 5]), field(5, &events), field(6, &actor)].concat();
        let frame = decode(&message).unwrap();
        assert_eq!((frame.player.as_str(), frame.character, frame.events), ("Me", true, vec![6, 2]));
        for (name, value) in [
            ("oxygen", Some(Value::Number(50.0))),
            ("health", None), // no maximum
            ("food", None),
            ("heart_rate", Some(Value::Number(0.0))), // zero is not sent
            ("intoxication", Some(Value::Number(2.0))),
            ("money", Some(Value::Number(150.0))),
            ("movement", text("eva")),
            ("role", None),
            ("location", text("Nyx > Station")),
            ("armistice", Some(Value::YesNo(false))),
            ("jurisdiction", None),
            ("breathable", Some(Value::YesNo(true))),
            ("in_vehicle", Some(Value::YesNo(false))),
            ("fuel", None),
            ("landed", None),
        ] {
            assert_eq!(get(&message, name), value, "{name}");
        }
        for end in message.len() - actor.len()..message.len() {
            assert_eq!(decode(&message[..end]), None, "cut at {end}");
        }
    }

    #[test]
    fn reads_the_vehicle() {
        let instruments = [float(2, 0.5), float(7, f32::MAX)].concat();
        let flight = [field(1, &[0x10, 3]), field(2, &field(4, &[0x10, 1])), field(3, &instruments)].concat();
        let state = [field(1, b"Ship"), vec![0x20, 1], field(7, &[0x50, 5]), field(8, &flight)].concat();
        let pods = [field(5, &[8, 1, 16, 20]), field(5, &[8, 1, 16, 4]), field(5, &[8, 2])].concat();
        let message = [field(3, &field(2, &state)), field(4, &pods)].concat();
        for (name, value) in [
            ("in_vehicle", Some(Value::YesNo(true))),
            ("vehicle", text("Ship")),
            ("vehicle_type", text("ship")),
            ("fuel", Some(Value::Number(50.0))),
            ("quantum_fuel", None),
            ("speed", Some(Value::Number(0.0))),
            ("ground_distance", None),
            ("hull", None),
            ("shields", None),
            ("landed", Some(Value::YesNo(false))),
            ("gear", text("deployed")),
            ("vtol", None),
            ("g_safe", Some(Value::YesNo(true))),
            ("coupled", None),
            ("warning.missile", text("major")),
            ("warning.hit", None),
            ("decoys", Some(Value::Number(24.0))),
            ("noise", Some(Value::Number(0.0))),
            ("breathable", None),
        ] {
            assert_eq!(get(&message, name), value, "{name}");
        }
    }

    #[test]
    fn an_empty_tank_is_not_the_same_as_no_instruments() {
        let fuel =
            |instruments: Vec<u8>| get(&field(3, &field(2, &field(8, &field(3, &instruments)))), "fuel");
        assert_eq!(fuel(float(1, 5.0)), None); // the captain's seat of an Idris
        assert_eq!(fuel([float(2, 0.0), float(1, 5.0)].concat()), None);
        assert_eq!(fuel(float(3, 0.5)), Some(Value::Number(0.0)));
        assert_eq!(fuel(float(2, 0.5)), Some(Value::Number(50.0))); // no quantum drive
    }

    #[test]
    fn no_character() {
        assert!(!decode(&[]).unwrap().character);
        // Better one warning too many than one too few.
        assert_eq!(get(&[0x32, 0], "breathable"), Some(Value::YesNo(false)));
        assert_eq!(get(&[], "breathable"), None);
        assert_eq!(decode(&[0x33]), None);
        assert_eq!(decode(&[0xff; 12]), None);
    }
}
