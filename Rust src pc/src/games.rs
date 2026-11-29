use eframe::egui;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameKind {
    Snake,
    Mines,
    Block,
}

impl GameKind {
    pub fn title(self, en: bool) -> &'static str {
        match (self, en) {
            (GameKind::Snake, false) => "Змейка",
            (GameKind::Snake, true) => "Snake",
            (GameKind::Mines, false) => "Сапёр",
            (GameKind::Mines, true) => "Minesweeper",
            (GameKind::Block, false) => "Блок Бласт",
            (GameKind::Block, true) => "Block Blast",
        }
    }
}

pub struct Games {
    pub open: bool,
    pub active: Option<GameKind>,
    pub snake: SnakeGame,
    pub mines: MinesGame,
    pub block: BlockGame,
}

impl Default for Games {
    fn default() -> Self {
        Games {
            open: false,
            active: None,
            snake: SnakeGame::new(),
            mines: MinesGame::new(),
            block: BlockGame::new(),
        }
    }
}

pub struct SnakeGame {
    pub snake: Vec<(i32, i32)>,
    pub dir: (i32, i32),
    pub food: (i32, i32),
    pub score: u32,
    pub alive: bool,
    pub started: bool,
    pub last_step: Instant,
    pub rng: u64,
}

impl SnakeGame {
    pub const SIZE: i32 = 20;

    pub fn new() -> Self {
        let mut game = SnakeGame {
            snake: vec![(9, 10), (8, 10), (7, 10)],
            dir: (1, 0),
            food: (14, 10),
            score: 0,
            alive: true,
            started: false,
            last_step: Instant::now(),
            rng: 0x9E3779B97F4A7C15,
        };
        game.place_food();
        game
    }

    fn rand(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 32) as u32
    }

    fn place_food(&mut self) {
        for _ in 0..500 {
            let x = (self.rand() % Self::SIZE as u32) as i32;
            let y = (self.rand() % Self::SIZE as u32) as i32;
            if !self.snake.contains(&(x, y)) {
                self.food = (x, y);
                return;
            }
        }
    }

    pub fn reset(&mut self) {
        *self = SnakeGame::new();
    }

    pub fn turn(&mut self, dx: i32, dy: i32) {
        if self.dir.0 + dx == 0 && self.dir.1 + dy == 0 {
            return;
        }
        self.dir = (dx, dy);
        self.started = true;
    }

    pub fn step(&mut self) -> bool {
        if !self.alive {
            return false;
        }
        let head = (self.snake[0].0 + self.dir.0, self.snake[0].1 + self.dir.1);
        if head.0 < 0 || head.1 < 0 || head.0 >= Self::SIZE || head.1 >= Self::SIZE {
            self.alive = false;
            return false;
        }
        let eating = head == self.food;
        let tail = *self.snake.last().unwrap();
        if self.snake.contains(&head) && !(head == tail && !eating) {
            self.alive = false;
            return false;
        }
        self.snake.insert(0, head);
        if eating {
            self.score += 1;
            self.place_food();
        } else {
            self.snake.pop();
        }
        true
    }

    pub fn tick(&mut self, now: Instant) {
        if !self.started {
            return;
        }
        if now.duration_since(self.last_step) >= Duration::from_millis(120) {
            self.last_step = now;
            self.step();
        }
    }
}

pub struct MinesGame {
    pub cols: usize,
    pub rows: usize,
    pub mines: usize,
    pub mine: Vec<bool>,
    pub open: Vec<bool>,
    pub flag: Vec<bool>,
    pub count: Vec<u8>,
    pub started: bool,
    pub dead: bool,
    pub won: bool,
    pub start_time: Instant,
    pub elapsed: f32,
    pub generated: bool,
    pub guard: u8,
    pub rng: u64,
}

impl MinesGame {
    pub fn new() -> Self {
        let cols = 12;
        let rows = 12;
        let cells = cols * rows;
        MinesGame {
            cols,
            rows,
            mines: 22,
            mine: vec![false; cells],
            open: vec![false; cells],
            flag: vec![false; cells],
            count: vec![0; cells],
            started: false,
            dead: false,
            won: false,
            start_time: Instant::now(),
            elapsed: 0.0,
            generated: false,
            guard: 2,
            rng: 0xC0FFEE123456789,
        }
    }

    fn rand(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 32) as u32
    }

    fn idx(&self, x: usize, y: usize) -> usize {
        y * self.cols + x
    }

    fn generate(&mut self, safe_x: usize, safe_y: usize) {
        let cells = self.cols * self.rows;
        self.mine = vec![false; cells];
        let mut placed = 0;
        while placed < self.mines.min(cells - 9) {
            let x = (self.rand() as usize) % self.cols;
            let y = (self.rand() as usize) % self.rows;
            if x.abs_diff(safe_x) <= 1 && y.abs_diff(safe_y) <= 1 {
                continue;
            }
            let i = self.idx(x, y);
            if !self.mine[i] {
                self.mine[i] = true;
                placed += 1;
            }
        }
        for y in 0..self.rows {
            for x in 0..self.cols {
                let mut n = 0u8;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < self.cols && (ny as usize) < self.rows {
                            if self.mine[self.idx(nx as usize, ny as usize)] {
                                n += 1;
                            }
                        }
                    }
                }
                let index = self.idx(x, y);
                self.count[index] = n;
            }
        }
        self.generated = true;
    }

    pub fn reset(&mut self) {
        *self = MinesGame::new();
    }

    pub fn reveal(&mut self, x: usize, y: usize) {
        if self.dead || self.won || self.flag[self.idx(x, y)] {
            return;
        }
        if !self.started {
            self.started = true;
            self.start_time = Instant::now();
        }
        if !self.generated {
            self.generate(x, y);
        }
        let i = self.idx(x, y);
        if self.open[i] {
            return;
        }
        if self.mine[i] {
            self.open[i] = true;
            self.dead = true;
            return;
        }
        let mut stack = vec![(x, y)];
        while let Some((cx, cy)) = stack.pop() {
            let ci = self.idx(cx, cy);
            if self.open[ci] || self.flag[ci] {
                continue;
            }
            self.open[ci] = true;
            if self.count[ci] == 0 {
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < self.cols && (ny as usize) < self.rows {
                            let ni = self.idx(nx as usize, ny as usize);
                            if !self.open[ni] && !self.flag[ni] && !self.mine[ni] {
                                stack.push((nx as usize, ny as usize));
                            }
                        }
                    }
                }
            }
        }
        self.check_win();
    }

    pub fn toggle_flag(&mut self, x: usize, y: usize) {
        if self.dead || self.won {
            return;
        }
        let i = self.idx(x, y);
        if !self.open[i] {
            self.flag[i] = !self.flag[i];
        }
    }

    fn check_win(&mut self) {
        let total = self.cols * self.rows;
        let opened = self.open.iter().filter(|v| **v).count();
        if opened + self.mines >= total {
            self.won = true;
        }
    }

    pub fn tick(&mut self) {
        if self.started && !self.dead && !self.won {
            self.elapsed = self.start_time.elapsed().as_secs_f32();
        }
    }
}

#[derive(Clone, Copy)]
pub struct Piece {
    pub cells: [(i32, i32); 5],
    pub len: usize,
    pub w: i32,
    pub h: i32,
    pub color: usize,
}

impl Piece {
    fn from_cells(cells: &[(i32, i32)], color: usize) -> Piece {
        let mut arr = [(0, 0); 5];
        for (i, c) in cells.iter().take(5).enumerate() {
            arr[i] = *c;
        }
        let w = cells.iter().map(|c| c.0).max().unwrap_or(0) + 1;
        let h = cells.iter().map(|c| c.1).max().unwrap_or(0) + 1;
        Piece {
            cells: arr,
            len: cells.len().min(5),
            w,
            h,
            color,
        }
    }
}

pub struct BlockGame {
    pub board: [[Option<usize>; 8]; 8],
    pub pieces: Vec<Piece>,
    pub selected: Option<usize>,
    pub score: u32,
    pub over: bool,
    pub rng: u64,
    pub flash: f32,
}

impl BlockGame {
    pub fn new() -> Self {
        let mut game = BlockGame {
            board: [[None; 8]; 8],
            pieces: Vec::new(),
            selected: None,
            score: 0,
            over: false,
            rng: 0xDEADBEEFCAFEBABE,
            flash: 0.0,
        };
        game.fill_pieces();
        game
    }

    fn rand(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 32) as u32
    }

    fn fill_pieces(&mut self) {
        const SHAPES: [&[(i32, i32)]; 10] = [
            &[(0, 0)],
            &[(0, 0), (1, 0)],
            &[(0, 0), (0, 1)],
            &[(0, 0), (1, 0), (2, 0)],
            &[(0, 0), (0, 1), (0, 2)],
            &[(0, 0), (1, 0), (0, 1), (1, 1)],
            &[(0, 0), (1, 0), (2, 0), (1, 1)],
            &[(1, 0), (0, 1), (1, 1), (2, 1)],
            &[(0, 0), (1, 0), (0, 1)],
            &[(0, 0), (1, 0), (2, 0), (0, 1), (1, 1)],
        ];
        self.pieces.clear();
        for _ in 0..3 {
            let idx = (self.rand() as usize) % SHAPES.len();
            let color = (self.rand() as usize) % 5;
            self.pieces.push(Piece::from_cells(SHAPES[idx], color));
        }
        self.selected = None;
    }

    pub fn reset(&mut self) {
        *self = BlockGame::new();
    }

    pub fn can_place(&self, piece: &Piece, x: i32, y: i32) -> bool {
        for i in 0..piece.len {
            let (dx, dy) = piece.cells[i];
            let px = x + dx;
            let py = y + dy;
            if px < 0 || py < 0 || px >= 8 || py >= 8 {
                return false;
            }
            if self.board[py as usize][px as usize].is_some() {
                return false;
            }
        }
        true
    }

    pub fn place(&mut self, index: usize, x: i32, y: i32) -> bool {
        let Some(piece) = self.pieces.get(index).copied() else {
            return false;
        };
        if !self.can_place(&piece, x, y) {
            return false;
        }
        for i in 0..piece.len {
            let (dx, dy) = piece.cells[i];
            self.board[(y + dy) as usize][(x + dx) as usize] = Some(piece.color);
        }
        self.score += 10 * piece.len as u32;
        let mut cleared = 0;
        for row in 0..8 {
            if self.board[row].iter().all(|v| v.is_some()) {
                for cell in &mut self.board[row] {
                    *cell = None;
                }
                cleared += 1;
            }
        }
        for col in 0..8 {
            if (0..8).all(|row| self.board[row][col].is_some()) {
                for row in 0..8 {
                    self.board[row][col] = None;
                }
                cleared += 1;
            }
        }
        if cleared > 0 {
            self.score += cleared * 100;
            self.flash = 1.0;
        }
        self.pieces.remove(index);
        self.selected = None;
        if self.pieces.is_empty() {
            self.fill_pieces();
        }
        self.over = !self.has_move();
        true
    }

    fn has_move(&self) -> bool {
        for piece in &self.pieces {
            for y in 0..8 {
                for x in 0..8 {
                    if self.can_place(piece, x as i32, y as i32) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

pub fn show_menu(
    ctx: &egui::Context,
    palette: &crate::theme::Palette,
    games: &mut Games,
    en: bool,
) {
    if !games.open {
        return;
    }
    let mut open = games.open;
    egui::Window::new(if en { "Games" } else { "Игры" })
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(330.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .frame(egui::Frame::window(&ctx.style()).fill(palette.card).stroke(egui::Stroke::new(1.0_f32, palette.line)))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            game_button(ui, palette, "🐍", GameKind::Snake.title(en), &mut games.active, GameKind::Snake);
            game_button(ui, palette, "💣", GameKind::Mines.title(en), &mut games.active, GameKind::Mines);
            game_button(ui, palette, "🧱", GameKind::Block.title(en), &mut games.active, GameKind::Block);
        });
    games.open = open;
    if games.active.is_some() {
        games.open = false;
    }
}

fn game_button(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    icon: &str,
    title: &str,
    active: &mut Option<GameKind>,
    kind: GameKind,
) {
    let button = egui::Button::new(
        egui::RichText::new(format!("{}  {}", icon, title))
            .size(14.5)
            .color(palette.text),
    )
    .fill(palette.card2)
    .stroke(egui::Stroke::new(1.0_f32, palette.line))
    .rounding(9.0)
    .min_size(egui::vec2(276.0, 34.0));
    if ui.add(button).clicked() {
        *active = Some(kind);
    }
}

pub fn show_snake(
    ctx: &egui::Context,
    palette: &crate::theme::Palette,
    game: &mut SnakeGame,
    best: &mut u32,
    en: bool,
) -> bool {
    let mut close = false;
    let mut open = true;
    egui::Window::new(GameKind::Snake.title(en))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .frame(egui::Frame::window(&ctx.style()).fill(palette.card).stroke(egui::Stroke::new(1.0_f32, palette.line)))
        .show(ctx, |ui| {
            let now = Instant::now();
            game.tick(now);
            ui.add_space(2.0);
            let board = ui.allocate_exact_size(egui::vec2(420.0, 420.0), egui::Sense::hover()).0;
            let painter = ui.painter().clone();
            painter.rect_filled(board, 12.0, palette.bg2);
            let cell = board.width() / SnakeGame::SIZE as f32;
            for y in 0..SnakeGame::SIZE {
                for x in 0..SnakeGame::SIZE {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(board.left() + x as f32 * cell, board.top() + y as f32 * cell),
                        egui::vec2(cell, cell),
                    );
                    painter.rect_stroke(r.shrink(1.0), 3.0, egui::Stroke::new(1.0_f32, palette.line));
                }
            }
            for (i, (x, y)) in game.snake.iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(board.left() + *x as f32 * cell, board.top() + *y as f32 * cell),
                    egui::vec2(cell, cell),
                );
                let color = if i == 0 { palette.accent } else { palette.accent.linear_multiply(0.72) };
                painter.rect_filled(r.shrink(2.0), 4.0, color);
            }
            let fr = egui::Rect::from_min_size(
                egui::pos2(board.left() + game.food.0 as f32 * cell, board.top() + game.food.1 as f32 * cell),
                egui::vec2(cell, cell),
            );
            painter.circle_filled(fr.center(), cell * 0.32, palette.ok);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(if en { "Restart" } else { "Заново" }).clicked() {
                    game.reset();
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {}  ·  {}: {}",
                        if en { "Score" } else { "Счёт" },
                        game.score,
                        if en { "Best" } else { "Рекорд" },
                        *best
                    ))
                    .color(palette.muted),
                );
            });
            if !game.started {
                ui.label(
                    egui::RichText::new(if en {
                        "Press an arrow key to start"
                    } else {
                        "Нажми стрелку, чтобы начать"
                    })
                    .size(11.5)
                    .color(palette.muted2),
                );
            }
            if !game.alive {
                ui.label(
                    egui::RichText::new(if en { "Game over — press Restart" } else { "Игра окончена — нажми «Заново»" })
                        .color(palette.err),
                );
            }
            let dir = {
                let mut dir = None;
                ui.input(|i| {
                    if i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W) {
                        dir = Some((0, -1));
                    } else if i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S) {
                        dir = Some((0, 1));
                    } else if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A) {
                        dir = Some((-1, 0));
                    } else if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D) {
                        dir = Some((1, 0));
                    }
                });
                dir
            };
            if let Some((dx, dy)) = dir {
                game.turn(dx, dy);
            }
        });
    if game.score > *best {
        *best = game.score;
    }
    if !open {
        close = true;
    }
    ctx.request_repaint_after(Duration::from_millis(60));
    close
}

pub fn show_mines(
    ctx: &egui::Context,
    palette: &crate::theme::Palette,
    game: &mut MinesGame,
    best: &mut u32,
    en: bool,
) -> bool {
    let mut open = true;
    egui::Window::new(GameKind::Mines.title(en))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .frame(egui::Frame::window(&ctx.style()).fill(palette.card).stroke(egui::Stroke::new(1.0_f32, palette.line)))
        .show(ctx, |ui| {
            game.tick();
            let size = 420.0;
            let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
            let painter = ui.painter().clone();
            let cell_w = rect.width() / game.cols as f32;
            let cell_h = rect.height() / game.rows as f32;
            if game.guard > 0 {
                game.guard -= 1;
            } else if let Some(pos) = response.interact_pointer_pos() {
                let x = ((pos.x - rect.left()) / cell_w).floor() as isize;
                let y = ((pos.y - rect.top()) / cell_h).floor() as isize;
                if x >= 0 && y >= 0 && (x as usize) < game.cols && (y as usize) < game.rows {
                    let x = x as usize;
                    let y = y as usize;
                    if response.clicked_by(egui::PointerButton::Secondary) {
                        game.toggle_flag(x, y);
                    } else if response.clicked_by(egui::PointerButton::Primary) {
                        game.reveal(x, y);
                    }
                }
            }
            for y in 0..game.rows {
                for x in 0..game.cols {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(rect.left() + x as f32 * cell_w, rect.top() + y as f32 * cell_h),
                        egui::vec2(cell_w, cell_h),
                    )
                    .shrink(2.0);
                    let i = y * game.cols + x;
                    let (fill, text, text_color) = if game.open[i] {
                        if game.mine[i] {
                            (palette.err.linear_multiply(0.55), "✹".to_string(), egui::Color32::WHITE)
                        } else {
                            (
                                palette.bg2,
                                if game.count[i] > 0 { game.count[i].to_string() } else { String::new() },
                                count_color(game.count[i], palette),
                            )
                        }
                    } else if game.flag[i] {
                        (palette.card2, "⚑".to_string(), palette.accent)
                    } else {
                        (palette.card2, String::new(), palette.text)
                    };
                    painter.rect_filled(r, 5.0, fill);
                    painter.rect_stroke(r, 5.0, egui::Stroke::new(1.0_f32, palette.line));
                    if !text.is_empty() {
                        painter.text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(15.0), text_color);
                    }
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(if en { "Restart" } else { "Заново" }).clicked() {
                    game.reset();
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {:.0}s  ·  {}: {}",
                        if en { "Time" } else { "Время" },
                        game.elapsed,
                        if en { "Best" } else { "Рекорд" },
                        *best
                    ))
                    .color(palette.muted),
                );
            });
            if game.dead {
                ui.label(egui::RichText::new(if en { "Boom! Restart to try again." } else { "Бум! Нажми «Заново»." }).color(palette.err));
            } else if game.won {
                ui.label(egui::RichText::new(if en { "Cleared!" } else { "Поле очищено!" }).color(palette.ok));
            }
        });
    if game.won {
        let t = game.elapsed.max(1.0) as u32;
        if *best == 0 || t < *best {
            *best = t;
        }
    }
    ctx.request_repaint_after(Duration::from_millis(250));
    !open
}

fn count_color(n: u8, palette: &crate::theme::Palette) -> egui::Color32 {
    match n {
        1 => egui::Color32::from_rgb(120, 170, 255),
        2 => egui::Color32::from_rgb(120, 220, 150),
        3 => palette.err,
        4 => egui::Color32::from_rgb(190, 140, 255),
        5 => egui::Color32::from_rgb(255, 180, 90),
        _ => palette.text,
    }
}

const BLOCK_COLORS: [egui::Color32; 5] = [
    egui::Color32::from_rgb(255, 79, 163),
    egui::Color32::from_rgb(255, 154, 74),
    egui::Color32::from_rgb(100, 150, 255),
    egui::Color32::from_rgb(88, 200, 140),
    egui::Color32::from_rgb(180, 120, 255),
];

pub fn show_block(
    ctx: &egui::Context,
    palette: &crate::theme::Palette,
    game: &mut BlockGame,
    best: &mut u32,
    en: bool,
) -> bool {
    let mut open = true;
    egui::Window::new(GameKind::Block.title(en))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .frame(egui::Frame::window(&ctx.style()).fill(palette.card).stroke(egui::Stroke::new(1.0_f32, palette.line)))
        .show(ctx, |ui| {
            if game.flash > 0.0 {
                game.flash = (game.flash - 0.02).max(0.0);
            }
            let board_size = 360.0;
            let (board, response) = ui.allocate_exact_size(egui::vec2(board_size, board_size), egui::Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(board, 12.0, palette.bg2);
            let cell = board.width() / 8.0;
            let mut hover = None;
            if let Some(pos) = response.hover_pos() {
                let x = ((pos.x - board.left()) / cell).floor();
                let y = ((pos.y - board.top()) / cell).floor();
                if x >= 0.0 && y >= 0.0 && x < 8.0 && y < 8.0 {
                    hover = Some((x as i32, y as i32));
                }
            }
            for y in 0..8 {
                for x in 0..8 {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(board.left() + x as f32 * cell, board.top() + y as f32 * cell),
                        egui::vec2(cell, cell),
                    );
                    painter.rect_stroke(r.shrink(1.5), 5.0, egui::Stroke::new(1.0_f32, palette.line));
                    if let Some(color) = game.board[y][x] {
                        painter.rect_filled(r.shrink(3.0), 6.0, BLOCK_COLORS[color % BLOCK_COLORS.len()]);
                    }
                }
            }
            if let (Some(sel), Some((hx, hy))) = (game.selected, hover) {
                if let Some(piece) = game.pieces.get(sel).copied() {
                    let x0 = hx - (piece.w - 1) / 2;
                    let y0 = hy - (piece.h - 1) / 2;
                    let valid = game.can_place(&piece, x0, y0);
                    let color = if valid { BLOCK_COLORS[piece.color % BLOCK_COLORS.len()] } else { palette.err };
                    for i in 0..piece.len {
                        let (dx, dy) = piece.cells[i];
                        let px = x0 + dx;
                        let py = y0 + dy;
                        if px < 0 || py < 0 || px >= 8 || py >= 8 {
                            continue;
                        }
                        let r = egui::Rect::from_min_size(
                            egui::pos2(board.left() + px as f32 * cell, board.top() + py as f32 * cell),
                            egui::vec2(cell, cell),
                        );
                        painter.rect_filled(r.shrink(3.0), 6.0, color.gamma_multiply(0.55));
                        painter.rect_stroke(r.shrink(3.0), 6.0, egui::Stroke::new(2.0_f32, color));
                    }
                }
            }
            if response.clicked() {
                if let (Some(sel), Some((hx, hy))) = (game.selected, hover) {
                    if let Some(piece) = game.pieces.get(sel).copied() {
                        let x0 = hx - (piece.w - 1) / 2;
                        let y0 = hy - (piece.h - 1) / 2;
                        if game.place(sel, x0, y0) && game.score > *best {
                            *best = game.score;
                        }
                    }
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for i in 0..game.pieces.len() {
                    let piece = game.pieces[i];
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::click());
                    let selected = game.selected == Some(i);
                    painter.rect_filled(r, 8.0, if selected { palette.accent.linear_multiply(0.25) } else { palette.card2 });
                    painter.rect_stroke(r, 8.0, egui::Stroke::new(1.0_f32, if selected { palette.accent } else { palette.line }));
                    let s = 15.0;
                    let ox = r.center().x - piece.w as f32 * s / 2.0;
                    let oy = r.center().y - piece.h as f32 * s / 2.0;
                    for k in 0..piece.len {
                        let (dx, dy) = piece.cells[k];
                        let cr = egui::Rect::from_min_size(
                            egui::pos2(ox + dx as f32 * s, oy + dy as f32 * s),
                            egui::vec2(s, s),
                        );
                        painter.rect_filled(cr.shrink(1.0), 3.0, BLOCK_COLORS[piece.color % BLOCK_COLORS.len()]);
                    }
                    if resp.clicked() {
                        game.selected = if selected { None } else { Some(i) };
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(if en { "Restart" } else { "Заново" }).clicked() {
                    game.reset();
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {}  ·  {}: {}",
                        if en { "Score" } else { "Счёт" },
                        game.score,
                        if en { "Best" } else { "Рекорд" },
                        *best
                    ))
                    .color(palette.muted),
                );
            });
            if game.over {
                ui.label(egui::RichText::new(if en { "No moves left — restart." } else { "Ходов больше нет — начни заново." }).color(palette.err));
            }
        });
    if game.score > *best {
        *best = game.score;
    }
    !open
}
