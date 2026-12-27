# What alerts can use

Every fact below can be used in `when`, in `say` as `{fuel}`, and in `show`. How that works
is described in [making-alerts.md](making-alerts.md). **Troubleshooting** in the window of The
Star Parable shows what each fact is right now.

A fact can be **unknown**: everything about the vehicle is unknown while you walk, and
everything but the log is unknown without telemetry. A condition never holds because of
something unknown, unless it asks for it: `helmet is unknown`.

## Facts

| Fact | Values | Meaning |
|---|---|---|
| `health` | number | Your health in percent |
| `oxygen` | number | Oxygen in your blood in percent |
| `food` | number | How well fed you are in percent. 0 is starving |
| `water` | number | How hydrated you are in percent |
| `body_temperature` | number | In degrees Celsius |
| `heart_rate` | number | Beats per minute |
| `gravity` | number | In g. 1 is normal on Earth |
| `pressure` | number | Air pressure around you in atmospheres |
| `intoxication` | number | 0 is sober, 1 mild, 2 intoxicated, 3 overdosed |
| `movement` | on_foot, eva, seated | How you move |
| `role` | pilot, gunner, crew | Your job while seated |
| `seat_mode` | inactive, flight, combat, turret, missile, scanning, mining, quantum, refuel, salvage | The mode of your seat |
| `money` | number | Your balance in aUEC |
| `crime_stat` | number | Your CrimeStat where you are. 0 is none |
| `breathable` | yes, no | Whether you can breathe the air without a helmet |
| `outside_temperature` | number | Around you, in degrees Celsius |
| `radiation` | number | How much radiation there is around you |
| `armistice` | yes, no | Whether you are in an armistice zone |
| `jurisdiction` | text | Whose law applies. Unknown where there is none |
| `location` | text | Where you are, for example `Stanton > Hurston > Lorville` |
| `location_id` | text | The same with the names that the game uses inside, which are the same in every language, such as `NyxSolarSystem > NyxStar` |
| `in_vehicle` | yes, no | Whether you control a vehicle. All facts below are unknown if not |
| `vehicle` | text | The name of the vehicle |
| `vehicle_type` | ship, ground, gravlev, boat | What it is |
| `hull` | number | Health of the vehicle and its parts in percent |
| `shields` | number | All shields together in percent |
| `fuel` | number | Hydrogen fuel in percent. Unknown while the vehicle is off, and in seats without its instruments |
| `quantum_fuel` | number | Quantum fuel in percent |
| `speed` | number | In meters per second |
| `altitude` | number | Meters above sea level. Unknown away from planets |
| `ground_distance` | number | Meters to the ground below you. Unknown in space |
| `climb` | number | Meters per second up. Below 0 you are sinking |
| `air_density` | number | Around the vehicle, in kg/m³. 0 in space |
| `heading` | number | Compass heading from 0 to 360 |
| `g_force` | number | In g |
| `boost` | number | Boost left in percent |
| `boosting` | yes, no | Whether you boost |
| `boost_critical` | yes, no | Whether the boost ran out and must recover |
| `landed` | yes, no | Whether the vehicle stands on something |
| `gear` | retracted, deploying, deployed, retracting | The landing gear |
| `vtol` | retracted, deploying, deployed, retracting | The VTOL thrusters |
| `coupled` | yes, no | Whether flight is coupled |
| `g_safe` | yes, no | Whether G-Safe is on |
| `cruise` | yes, no | Whether cruise control is on |
| `speed_limiter` | yes, no | Whether the speed limiter is on |
| `lights` | yes, no | Whether the outside lights are on |
| `doors` | open, closed | The doors of the vehicle |
| `door_lock` | unlocked, locked | Their locks |
| `master_mode` | nav, scm, stealth | The master mode |
| `mode_ready` | yes, no | No while the master mode still changes |
| `quantum` | off, idle, aligning, traveling, cooldown | What the quantum drive does |
| `quantum_target` | text | Where the quantum jump goes |
| `quantum_eta` | number | Seconds left of the quantum jump |
| `quantum_distance` | number | Meters left of the quantum jump |
| `decoys` | number | Decoys left |
| `noise` | number | Noise charges left |
| `stick_shaker` | number | How much the stick shakes before a stall, in percent |
| `power.plants` | yes, no | Whether the power plants are on |
| `power.engines` | yes, no | Whether the engines are on |
| `power.weapons` | yes, no | Whether the weapons are on |
| `power.coolers` | yes, no | Whether the coolers are on |
| `power.life_support` | yes, no | Whether life support is on |
| `power.gravity` | yes, no | Whether the gravity generators are on |
| `power.sensors` | yes, no | Whether the radar is on |
| `power.shields` | yes, no | Whether the shield generators are on |
| `warning.power` | ok, off, minor, major | Warning light for power |
| `warning.weapons` | ok, off, minor, major | Warning light for weapons |
| `warning.thrusters` | ok, off, minor, major | Warning light for thrusters |
| `warning.shields` | ok, off, minor, major | Warning light for shields |
| `warning.cooling` | ok, off, minor, major | Warning light for cooling |
| `warning.quantum` | ok, off, minor, major | Warning light for the quantum drive |
| `warning.radar` | ok, off, minor, major | Warning light for the radar |
| `warning.proximity` | ok, off, minor, major | Warning light for something close |
| `warning.hit` | ok, off, minor, major | Warning light for a hit |
| `warning.missile` | ok, off, minor, major | Warning light for an incoming missile |
| `game_state` | menu, loading, playing | What the game does |
| `menu_open` | yes, no | Whether the pause menu is open |
| `game_mode` | text | For example `SC_Default` |
| `fps` | number | Frames per second. Only with the debug info of the game on, like the next three |
| `ping` | number | Time to the server and back in milliseconds |
| `packet_loss` | number | Lost data in percent |
| `server_fps` | number | Frames per second of the server |
| `decoys_missing` | number | How many fewer than the most this ship had since the program was started |
| `noise_missing` | number | The same for noise charges |
| `helmet` | on, off | Your helmet. Comes from `Game.log`, not from telemetry |
| `contract_favorite` | first, second, third, no | Whether the contract you accepted last is one of your three favorites: those you took most often in the last 30 days, and at least 5 times. Comes from `Game.log` and needs the game in English |
| `entered` | first, again, after_crash | How you got into the game: for the first time since the program was started or in 4 hours, again, or after a crash, which comes from `Game.log`. Unknown while you are not in the game |
| `arrived` | text | The place you just arrived at, as a `[place]` of an alert calls it. Each place comes once a session, half a minute after you got there, not in a fight, and only after a quantum jump or a jump tunnel. It stays for a minute. Unknown otherwise |
| `jump_to` | text | In a jump tunnel: the system it leads to, as soon as the game knows, such as `nyx`. It stays for a minute. Comes from telemetry and `Game.log`. Unknown otherwise |
| `safe_place` | yes, no | Whether you are in an armistice zone, or still at a place where you were in one or woke up. That includes the hangar of a station, which is no armistice zone itself |

Facts come from the game's telemetry, about 20 times a second. Texts are in the language of
your game. `fps`, `ping`, `packet_loss` and `server_fps` need the console variable
`server.game.telemetry.debug.displayinfo`, which is off by default.

## Moments

For `on = event ...`:

| Event | When |
|---|---|
| `spawn` | Your character appears in the world |
| `downed` | You are incapacitated, and can still be revived |
| `dead` | You died. The game does not say of what. `health` is 0 a moment before |
| `respawn` | You are back after dying. Don't rely on it: it did not come when we tried it in December 2026. `health` above 0 did |
| `enter_seat` | You sat down in a vehicle, a turret or another seat |
| `leave_seat` | You left it |

For `on = notice ...`, notices on your HUD. These texts were seen in the English game. CIG
does not document them, and any patch can change them:

| Notice | What `*` stands for |
|---|---|
| `Contract Accepted: *` | The contract |
| `Contract Complete: *` | The contract |
| `Contract Failed: *` | The contract |
| `New Objective: *` | The objective |
| `Objective Complete: *` | The objective |
| `Awarded * aUEC` | The amount |
| `Fined * UEC` | The amount |
| `CrimeStat Rating Increased` | |
| `Incapacitated` | |
| `Entered Monitored Space`, `Exited Monitored Space` | |
| `Monitored Space Down`, `Monitored Space Restored` | |
| `Leaving Armistice Zone` | |
| `Entered * Jurisdiction` | Whose law applies |
| `Hangar Request Completed` | |

For `on = log ...`, any line in `Game.log`. Open the file to see what is in it: it is in the
folder of the game, for example `StarCitizen\LIVE\Game.log`.
