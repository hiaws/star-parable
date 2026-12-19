//! Reads the few values we need from a telemetry message and skips the rest.
//!
//! The field numbers come from TelemetryStreamResponse in CIG's Star Citizen
//! SDK 5.0.4 (api.proto and types.proto). A game patch can change them.

/// The player's character.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actor {
    pub oxygen: f32,
    pub oxygen_max: f32,
    pub player_name: String,
    pub breathable: bool,
}

enum Value<'a> {
    Number(u64),
    Float(f32),
    Bytes(&'a [u8]),
    Other,
}

/// None if the message is malformed, Some(None) while there is no character.
pub fn decode(message: &[u8]) -> Option<Option<Actor>> {
    let mut found = None;
    each_field(message, |field| match field {
        (6, Value::Bytes(actor)) => found.get_or_insert_with(Actor::default).read(actor),
        _ => Some(()),
    })?;
    Some(found)
}

impl Actor {
    fn read(&mut self, message: &[u8]) -> Option<()> {
        each_field(message, |field| match field {
            (1, Value::Bytes(vitals)) => each_field(vitals, |field| match field {
                (2, Value::Bytes(oxygen)) => each_field(oxygen, |field| {
                    match field {
                        (1, Value::Float(current)) => self.oxygen = current,
                        (2, Value::Float(max)) => self.oxygen_max = max,
                        _ => {}
                    }
                    Some(())
                }),
                _ => Some(()),
            }),
            (2, Value::Bytes(state)) => each_field(state, |field| {
                if let (9, Value::Bytes(name)) = field {
                    self.player_name = String::from_utf8(name.to_vec()).ok()?;
                }
                Some(())
            }),
            (3, Value::Bytes(environment)) => each_field(environment, |field| {
                if let (3, Value::Number(breathable)) = field {
                    self.breathable = breathable != 0;
                }
                Some(())
            }),
            _ => Some(()),
        })
    }
}

/// Calls `handle` with the number and value of every field of a Protocol Buffers message.
fn each_field<'a>(mut data: &'a [u8], mut handle: impl FnMut((u64, Value<'a>)) -> Option<()>) -> Option<()> {
    while !data.is_empty() {
        let key = varint(&mut data)?;
        let value = match key & 7 {
            0 => Value::Number(varint(&mut data)?),
            1 => {
                take(&mut data, 8)?;
                Value::Other
            }
            2 => {
                let length = usize::try_from(varint(&mut data)?).ok()?;
                Value::Bytes(take(&mut data, length)?)
            }
            5 => Value::Float(f32::from_le_bytes(take(&mut data, 4)?.try_into().ok()?)),
            _ => return None,
        };
        handle((key >> 3, value))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A field that holds bytes or another message.
    fn field(number: u8, content: &[u8]) -> Vec<u8> {
        [&[number << 3 | 2, content.len() as u8], content].concat()
    }

    #[test]
    fn reads_the_player() {
        let oxygen = [&[0x0d][..], &0.25f32.to_le_bytes(), &[0x15], &0.5f32.to_le_bytes()].concat();
        let vitals = [field(1, &oxygen[..5]), field(2, &oxygen), vec![0x50, 2]].concat();
        let state = [vec![0x20, 0x96, 0x01], field(9, b"Me"), vec![0x19, 1, 2, 3, 4, 5, 6, 7, 8]].concat();
        let actor = [field(1, &vitals), field(2, &state), field(3, &[0x18, 1])].concat();
        let message = [field(1, &[0x08, 5]), field(6, &actor)].concat();
        let expected = Actor { oxygen: 0.25, oxygen_max: 0.5, player_name: "Me".into(), breathable: true };
        assert_eq!(decode(&message), Some(Some(expected)));
        for end in 5..message.len() {
            assert_eq!(decode(&message[..end]), None, "cut at {end}");
        }
    }

    #[test]
    fn no_character() {
        assert_eq!(decode(&[]), Some(None));
        assert_eq!(decode(&[0x32, 0]), Some(Some(Actor::default())));
        assert_eq!(decode(&[0x33]), None);
        assert_eq!(decode(&[0xff; 12]), None);
    }
}
