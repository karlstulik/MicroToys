mod car;
mod fx;
mod track;

use car::*;
use macroquad::prelude::*;
use track::Track;

const PRIZES: [u32; 4] = [1000, 600, 300, 100];
const RIVALS: [(&str, Color); 3] = [("Madman", RED), ("Hurricane", BLUE), ("Jammin'", YELLOW)];

#[derive(Clone, Copy)]
enum State {
    Countdown(f32),
    Race,
    Results,
    Shop,
}

struct Game {
    track: Track,
    cars: Vec<Car>, // cars[0] is the player
    state: State,
    upgrades: Upgrades,
    money: u32,
    race_no: u32,
    next_place: usize,
    last_prize: u32,
    fx: fx::Fx,
}

fn window_conf() -> Conf {
    Conf { window_title: "MicroToys".to_string(), window_width: 1024, window_height: 880, ..Default::default() }
}

impl Game {
    fn new() -> Self {
        let mut g = Game {
            track: Track::generate(),
            cars: vec![],
            state: State::Shop,
            upgrades: Upgrades::default(),
            money: 0,
            race_no: 0,
            next_place: 1,
            last_prize: 0,
            fx: fx::Fx::new(),
        };
        g.start_race();
        g
    }

    fn start_race(&mut self) {
        self.track = Track::generate(); // a new random map every race
        let p0 = self.track.points[0];
        let dir = (self.track.points[1] - p0).normalize();
        let nrm = vec2(-dir.y, dir.x);
        let angle = dir.y.atan2(dir.x);
        let slot = |i: usize| p0 - dir * (20.0 + 28.0 * (i / 2) as f32) + nrm * if i % 2 == 0 { -16.0 } else { 16.0 };

        self.cars.clear();
        self.fx.clear();
        self.cars.push(Car::new(slot(3), angle, GREEN, true, self.upgrades));
        for (i, (_, color)) in RIVALS.iter().enumerate() {
            // Rivals get a little stronger each race.
            let lvl = (self.race_no / 2 + i as u32) % 3;
            let up = Upgrades { accel: lvl, top_speed: lvl, tires: lvl, nitro: 0 };
            let mut rival = Car::new(slot(i), angle, *color, false, up);
            rival.kind = (i + 1) % car::KINDS;
            self.cars.push(rival);
        }
        self.next_place = 1;
        self.state = State::Countdown(3.0);
    }

    fn update(&mut self) {
        let dt = get_frame_time().min(0.05);
        match self.state {
            State::Countdown(t) => {
                let t = t - dt;
                self.state = if t <= 0.0 { State::Race } else { State::Countdown(t) };
            }
            State::Race => self.update_race(dt),
            State::Results => {
                if is_key_pressed(KeyCode::Enter) {
                    self.state = State::Shop;
                }
            }
            State::Shop => {
                let costs = [self.cost(self.upgrades.accel), self.cost(self.upgrades.top_speed), self.cost(self.upgrades.tires), self.cost(self.upgrades.nitro)];
                let keys = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4];
                for (i, key) in keys.iter().enumerate() {
                    if is_key_pressed(*key) && self.money >= costs[i] {
                        let slot = match i {
                            0 => &mut self.upgrades.accel,
                            1 => &mut self.upgrades.top_speed,
                            2 => &mut self.upgrades.tires,
                            _ => &mut self.upgrades.nitro,
                        };
                        if *slot < MAX_LEVEL {
                            *slot += 1;
                            self.money -= costs[i];
                        }
                    }
                }
                if is_key_pressed(KeyCode::Enter) {
                    self.race_no += 1;
                    self.start_race();
                }
            }
        }
    }

    fn cost(&self, level: u32) -> u32 {
        200 * (level + 1)
    }

    fn update_race(&mut self, dt: f32) {
        let throttle = if is_key_down(KeyCode::Up) { 1.0 } else { 0.0 };
        let steer = is_key_down(KeyCode::Right) as i32 as f32 - is_key_down(KeyCode::Left) as i32 as f32;
        if is_key_pressed(KeyCode::Space) {
            self.cars[0].use_nitro();
        }

        for i in 0..self.cars.len() {
            let auto = self.cars[i].is_player && std::env::var("MICROTOYS_AUTO").is_ok(); // debug autopilot
            let (t, s) = if self.cars[i].is_player && !auto { (throttle, steer) } else { self.cars[i].ai_controls(&self.track) };
            if self.cars[i].place.is_some() {
                // Finished: roll to a stop.
                self.cars[i].update(dt, 0.0, 0.0, &self.track);
            } else {
                self.cars[i].update(dt, t, s, &self.track);
                if i != 0 && self.cars[i].nitro_charges > 0 && rand::gen_range(0.0, 1.0) < 0.004 {
                    self.cars[i].use_nitro();
                }
                if self.cars[i].lap >= LAPS {
                    self.cars[i].place = Some(self.next_place);
                    self.next_place += 1;
                }
            }
        }
        for (at, strength) in collide(&mut self.cars) {
            let z = self.track.height_at(at);
            let col = Color::from_rgba(215, 205, 190, 255);
            self.fx.burst(at, z + 3.0, strength * 3.0, col);
        }
        self.fx.update(dt, &mut self.cars, &self.track);

        if let Some(place) = self.cars[0].place {
            // End once the player has finished; award cash by finish order.
            self.last_prize = PRIZES[(place - 1).min(PRIZES.len() - 1)];
            self.money += self.last_prize;
            self.state = State::Results;
        }
    }

    fn standings(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.cars.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |i: usize| match self.cars[i].place {
                Some(p) => 1000.0 - p as f32,
                None => self.cars[i].progress(&self.track),
            };
            key(b).partial_cmp(&key(a)).unwrap()
        });
        order
    }

    fn draw(&self) {
        self.track.draw_scene(&self.cars, &self.fx);
        let player = &self.cars[0];
        let order = self.standings();
        let pos = order.iter().position(|&i| i == 0).unwrap() + 1;
        draw_text(&format!("Race {}  Lap {}/{}  Pos {}/4  Nitro {}  ${}", self.race_no + 1, (player.lap + 1).min(LAPS), LAPS, pos, player.nitro_charges, self.money), 10.0, 24.0, 28.0, WHITE);

        match &self.state {
            State::Countdown(t) => center(&format!("{}", t.ceil() as i32), 120.0),
            State::Race => {}
            State::Results => {
                dim();
                center(&format!("Finished {}!  +${}", self.cars[0].place.unwrap_or(4), self.last_prize), 48.0);
                draw_text("Press Enter for the shop", 380.0, 360.0, 28.0, WHITE);
            }
            State::Shop => {
                dim();
                center("SHOP", 48.0);
                let u = &self.upgrades;
                let items = [("1 Acceleration", u.accel), ("2 Top Speed", u.top_speed), ("3 Tires", u.tires), ("4 Nitro", u.nitro)];
                for (i, (name, lvl)) in items.iter().enumerate() {
                    let price = if *lvl >= MAX_LEVEL { "MAX".to_string() } else { format!("${}", self.cost(*lvl)) };
                    draw_text(&format!("{:<16} lvl {}   {}", name, lvl, price), 300.0, 260.0 + 36.0 * i as f32, 30.0, WHITE);
                }
                draw_text(&format!("Cash: ${}", self.money), 300.0, 230.0, 30.0, YELLOW);
                draw_text("Press Enter to race", 300.0, 450.0, 30.0, WHITE);
            }
        }
        if matches!(self.state, State::Countdown(_) | State::Race) {
            draw_text("Up: gas   Left/Right: steer   Space: nitro", 10.0, 630.0, 22.0, LIGHTGRAY);
        }
    }
}

fn dim() {
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.65));
}

fn center(text: &str, size: f32) {
    let d = measure_text(text, None, size as u16, 1.0);
    draw_text(text, (screen_width() - d.width) / 2.0, 200.0, size, WHITE);
}

#[macroquad::main(window_conf)]
async fn main() {
    // Debug helpers: MICROTOYS_SEED fixes the random map, MICROTOYS_SHOT=<file.png> saves a
    // screenshot after MICROTOYS_FRAMES frames (default 60) and quits.
    let env = |k: &str| std::env::var(k).ok();
    let seed = env("MICROTOYS_SEED").and_then(|s| s.parse().ok()).unwrap_or(macroquad::miniquad::date::now() as u64);
    rand::srand(seed);
    let shot = env("MICROTOYS_SHOT");
    let shot_frame: u32 = env("MICROTOYS_FRAMES").and_then(|s| s.parse().ok()).unwrap_or(60);
    let mut game = Game::new();
    let mut frame = 0;
    loop {
        game.update();
        game.draw();
        frame += 1;
        if let Some(path) = &shot {
            if frame == shot_frame {
                get_screen_data().export_png(path);
                break;
            }
        }
        next_frame().await;
    }
}
