use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
    execute,
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation,
        ScrollbarState, Table, TableState, Tabs, Wrap,
    },
    Terminal,
};
use reflog_core::config;
use reflog_core::db::query_to_json;
use rusqlite::Connection;
use std::io;
use std::time::{Duration, Instant};

const BG: Color = Color::Rgb(13, 17, 23);
const BG_SURFACE: Color = Color::Rgb(22, 27, 34);
const BG_HIGHLIGHT: Color = Color::Rgb(33, 38, 45);
const BORDER: Color = Color::Rgb(48, 54, 61);
const TEXT: Color = Color::Rgb(230, 237, 243);
const TEXT_MUTED: Color = Color::Rgb(125, 133, 144);
const ACCENT: Color = Color::Rgb(88, 166, 255);
const GREEN: Color = Color::Rgb(63, 185, 80);
const RED: Color = Color::Rgb(248, 81, 73);
const ORANGE: Color = Color::Rgb(210, 153, 34);
const PURPLE: Color = Color::Rgb(188, 140, 255);
const TAB_ACTIVE: Color = Color::Rgb(253, 140, 115);

#[derive(Clone, Copy, PartialEq)]
enum Tab { Prs, Branches, Builds, Board }
const TABS: [Tab; 4] = [Tab::Prs, Tab::Branches, Tab::Builds, Tab::Board];
const TAB_TITLES: [&str; 4] = [" PRs ", " Branches ", " Builds ", " Board "];

struct App {
    tab: usize, table: TableState, data: Data, detail: bool, last_refresh: Instant,
}
struct Data { prs: Vec<serde_json::Value>, branches: Vec<serde_json::Value>, builds: Vec<serde_json::Value>, board: Vec<serde_json::Value> }

impl App {
    fn new() -> Self {
        let mut app = App { tab: 0, table: TableState::default(), data: Data { prs: vec![], branches: vec![], builds: vec![], board: vec![] }, detail: false, last_refresh: Instant::now() };
        app.load(); if !app.items().is_empty() { app.table.select(Some(0)); } app
    }
    fn load(&mut self) {
        if let Ok(c) = open_db() {
            self.data.prs = q(&c, "SELECT p.*, r.name as repo_name FROM pull_requests p JOIN repos r ON r.id = p.repo_id WHERE p.status = 'active' ORDER BY p.created_date DESC");
            self.data.branches = q(&c, "SELECT b.*, r.name as repo_name FROM branches b JOIN repos r ON r.id = b.repo_id ORDER BY b.last_commit_date DESC");
            self.data.builds = q(&c, "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id ORDER BY b.start_time DESC LIMIT 30");
            self.data.board = q(&c, "SELECT * FROM board_items ORDER BY board_column, position");
        }
        self.last_refresh = Instant::now();
    }
    fn items(&self) -> &[serde_json::Value] {
        match TABS[self.tab] { Tab::Prs => &self.data.prs, Tab::Branches => &self.data.branches, Tab::Builds => &self.data.builds, Tab::Board => &self.data.board }
    }
    fn selected(&self) -> Option<&serde_json::Value> { self.table.selected().and_then(|i| self.items().get(i)) }
    fn down(&mut self) { let n = self.items().len(); if n == 0 { return; } let i = self.table.selected().map(|s| (s+1).min(n-1)).unwrap_or(0); self.table.select(Some(i)); }
    fn up(&mut self) { if self.items().is_empty() { return; } let i = self.table.selected().map(|s| s.saturating_sub(1)).unwrap_or(0); self.table.select(Some(i)); }
    fn set_tab(&mut self, t: usize) { self.tab = t; self.detail = false; self.table.select(if self.items().is_empty() { None } else { Some(0) }); }
    fn next_tab(&mut self) { self.set_tab((self.tab + 1) % TABS.len()); }
    fn prev_tab(&mut self) { self.set_tab(if self.tab == 0 { TABS.len() - 1 } else { self.tab - 1 }); }
    fn counts(&self) -> [usize; 4] { [self.data.prs.len(), self.data.branches.len(), self.data.builds.len(), self.data.board.len()] }
}

fn open_db() -> Result<Connection, String> { Connection::open(config::db_path()).map_err(|e| format!("{e}")) }
fn q(c: &Connection, sql: &str) -> Vec<serde_json::Value> { query_to_json(c, sql, &[]).unwrap_or_default() }

fn ago(ts: &str) -> String {
    if ts.is_empty() { return "—".into(); }
    chrono::DateTime::parse_from_rfc3339(ts).or_else(|_| chrono::DateTime::parse_from_str(ts, "%Y-%m-%dT%H:%M:%S%.fZ"))
        .map(|dt| { let m = (chrono::Utc::now() - dt.with_timezone(&chrono::Utc)).num_minutes(); if m < 1 { "now".into() } else if m < 60 { format!("{}m", m) } else if m < 1440 { format!("{}h", m/60) } else { format!("{}d", m/1440) } })
        .unwrap_or_else(|_| "—".into())
}
fn dur(s: &str, e: &str) -> String {
    let s = chrono::DateTime::parse_from_rfc3339(s).or_else(|_| chrono::DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.fZ"));
    let e = chrono::DateTime::parse_from_rfc3339(e).or_else(|_| chrono::DateTime::parse_from_str(e, "%Y-%m-%dT%H:%M:%S%.fZ"));
    match (s, e) { (Ok(s), Ok(e)) => { let sec = (e-s).num_seconds(); format!("{}m {:02}s", sec/60, sec%60) } _ => "—".into() }
}
fn rv_short(json: &str) -> String {
    serde_json::from_str::<Vec<serde_json::Value>>(json).unwrap_or_default().iter()
        .filter(|r| !r["name"].as_str().unwrap_or("").starts_with("[TEAM"))
        .map(|r| { let n = r["name"].as_str().unwrap_or("").split(' ').next().unwrap_or(""); match r["vote"].as_i64().unwrap_or(0) { 10 => format!("{}✓", n), 5 => format!("{}~", n), -5 => format!("{}⏳", n), -10 => format!("{}✗", n), _ => n.to_string() } })
        .collect::<Vec<_>>().join("  ")
}

fn draw(f: &mut ratatui::Frame, app: &mut App) {
    let chunks = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(3), Constraint::Min(8), Constraint::Length(2)]).split(f.area());
    draw_header(f, app, chunks[0]);
    if app.detail {
        let body = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Percentage(58), Constraint::Percentage(42)]).split(chunks[1]);
        draw_table(f, app, body[0]);
        draw_detail(f, app, body[1]);
    } else {
        draw_table(f, app, chunks[1]);
    }
    draw_footer(f, app, chunks[2]);
}

fn draw_header(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let c = app.counts();
    let titles: Vec<Line> = TAB_TITLES.iter().enumerate().map(|(i, t)| Line::from(format!("{}{}", t, c[i]))).collect();
    let block = Block::default().title(Line::from(vec![Span::styled(" ⎇ ", Style::default().fg(TEXT_MUTED)), Span::styled("reflog ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD))])).borders(Borders::BOTTOM).border_type(BorderType::Rounded).border_style(Style::default().fg(BORDER)).style(Style::default().bg(BG_SURFACE));
    f.render_widget(Tabs::new(titles).select(app.tab).highlight_style(Style::default().fg(TAB_ACTIVE).add_modifier(Modifier::BOLD)).style(Style::default().fg(TEXT_MUTED)).divider(Span::styled(" │ ", Style::default().fg(BORDER))).block(block), area);
}

fn draw_table(f: &mut ratatui::Frame, app: &mut App, area: Rect) {
    let hs = Style::default().fg(TEXT_MUTED).add_modifier(Modifier::BOLD).bg(BG_SURFACE);
    let hi = Style::default().bg(BG_HIGHLIGHT).fg(TEXT).add_modifier(Modifier::BOLD);
    let block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(BORDER)).style(Style::default().bg(BG));

    let (header, rows, widths) = match TABS[app.tab] {
        Tab::Prs => {
            let h = Row::new(["Repo", "PR", "���", "Reviewers", "Age"]).style(hs).height(1);
            let r: Vec<Row> = app.data.prs.iter().map(|pr| {
                let ic = if pr["is_draft"].as_i64() == Some(1) { ("○", TEXT_MUTED) } else if pr["status"].as_str() == Some("completed") { ("●", PURPLE) } else { ("●", GREEN) };
                let t = pr["thread_count_active"].as_i64().unwrap_or(0);
                Row::new(vec![
                    Cell::from(pr["repo_name"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(Line::from(vec![Span::styled(format!("{} ", ic.0), Style::default().fg(ic.1)), Span::styled(format!("#{}: ", pr["pr_id"].as_i64().unwrap_or(0)), Style::default().fg(ACCENT)), Span::styled(pr["title"].as_str().unwrap_or("").to_string(), Style::default().fg(TEXT))])),
                    Cell::from(if t > 0 { format!("{}", t) } else { String::new() }).style(Style::default().fg(ORANGE)),
                    Cell::from(pr["reviewers"].as_str().map(rv_short).unwrap_or_default()).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(ago(pr["created_date"].as_str().unwrap_or(""))).style(Style::default().fg(TEXT_MUTED)),
                ]).height(1)
            }).collect();
            (h, r, vec![Constraint::Percentage(14), Constraint::Percentage(44), Constraint::Percentage(5), Constraint::Percentage(25), Constraint::Percentage(12)])
        }
        Tab::Branches => {
            let h = Row::new(["Repo", "Branch", "Last Commit", "Age"]).style(hs).height(1);
            let r: Vec<Row> = app.data.branches.iter().map(|b| {
                let wt = if b["is_worktree"].as_i64() == Some(1) { " ⬡" } else { "" };
                Row::new(vec![
                    Cell::from(b["repo_name"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(Line::from(vec![Span::styled(b["branch_name"].as_str().unwrap_or("").to_string(), Style::default().fg(ACCENT)), Span::styled(wt, Style::default().fg(ORANGE))])),
                    Cell::from(b["last_commit_msg"].as_str().unwrap_or("").chars().take(45).collect::<String>()).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(ago(b["last_commit_date"].as_str().unwrap_or(""))).style(Style::default().fg(TEXT_MUTED)),
                ]).height(1)
            }).collect();
            (h, r, vec![Constraint::Percentage(16), Constraint::Percentage(34), Constraint::Percentage(38), Constraint::Percentage(12)])
        }
        Tab::Builds => {
            let h = Row::new(["Repo", "Pipeline", "Result", "Branch", "Duration", "Age"]).style(hs).height(1);
            let r: Vec<Row> = app.data.builds.iter().map(|b| {
                let res = b["result"].as_str().unwrap_or(b["status"].as_str().unwrap_or(""));
                let (rt, rc) = match res { "succeeded" => ("✓ pass", GREEN), "failed" => ("✗ fail", RED), "canceled" => ("⊘ cancel", TEXT_MUTED), "inProgress" => ("▸ running", ACCENT), _ => (res, TEXT_MUTED) };
                Row::new(vec![
                    Cell::from(b["repo_name"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(b["pipeline_name"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT)),
                    Cell::from(rt.to_string()).style(Style::default().fg(rc)),
                    Cell::from(b["source_branch"].as_str().unwrap_or("").to_string()).style(Style::default().fg(ACCENT)),
                    Cell::from(dur(b["start_time"].as_str().unwrap_or(""), b["finish_time"].as_str().unwrap_or(""))).style(Style::default().fg(TEXT_MUTED)),
                    Cell::from(ago(b["start_time"].as_str().unwrap_or(""))).style(Style::default().fg(TEXT_MUTED)),
                ]).height(1)
            }).collect();
            (h, r, vec![Constraint::Percentage(14), Constraint::Percentage(22), Constraint::Percentage(11), Constraint::Percentage(28), Constraint::Percentage(12), Constraint::Percentage(13)])
        }
        Tab::Board => {
            let h = Row::new(["Column", "Title", "PR", "Priority"]).style(hs).height(1);
            let r: Vec<Row> = app.data.board.iter().map(|b| {
                let cc = match b["board_column"].as_str().unwrap_or("") { "inbox" => TEXT_MUTED, "today" => ORANGE, "in_progress" => ACCENT, "to_be_released" => PURPLE, "done" => GREEN, _ => TEXT_MUTED };
                Row::new(vec![
                    Cell::from(b["board_column"].as_str().unwrap_or("").replace('_', " ")).style(Style::default().fg(cc)),
                    Cell::from(b["title"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT)),
                    Cell::from(b["pr_id"].as_i64().map(|id| format!("#{}", id)).unwrap_or_default()).style(Style::default().fg(ACCENT)),
                    Cell::from(b["priority"].as_str().unwrap_or("").to_string()).style(Style::default().fg(TEXT_MUTED)),
                ]).height(1)
            }).collect();
            (h, r, vec![Constraint::Percentage(16), Constraint::Percentage(48), Constraint::Percentage(16), Constraint::Percentage(20)])
        }
    };

    let table = Table::new(rows, &widths).header(header).highlight_style(hi).highlight_symbol(" ▸ ").block(block);
    f.render_stateful_widget(table, area, &mut app.table);

    let n = app.items().len();
    if n > 0 {
        let mut ss = ScrollbarState::new(n).position(app.table.selected().unwrap_or(0));
        f.render_stateful_widget(Scrollbar::new(ScrollbarOrientation::VerticalRight).style(Style::default().fg(BORDER)), area.inner(Margin { vertical: 1, horizontal: 0 }), &mut ss);
    }
}

fn draw_detail(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let item = match app.selected() { Some(i) => i, None => { f.render_widget(Paragraph::new(" No selection").style(Style::default().fg(TEXT_MUTED)).block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(BORDER)).style(Style::default().bg(BG_SURFACE))), area); return; } };
    let mut lines: Vec<Line> = vec![Line::from("")];

    match TABS[app.tab] {
        Tab::Prs => {
            let ic = if item["is_draft"].as_i64() == Some(1) { ("○ DRAFT", TEXT_MUTED) } else if item["status"].as_str() == Some("completed") { ("● MERGED", PURPLE) } else { ("● ACTIVE", GREEN) };
            lines.push(Line::from(vec![Span::styled(format!(" {} ", ic.0), Style::default().fg(ic.1)), Span::styled(format!("  #{}", item["pr_id"].as_i64().unwrap_or(0)), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))]));
            lines.push(Line::from(Span::styled(format!(" {}", item["title"].as_str().unwrap_or("")), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))));
            lines.push(Line::from(""));
            if let Some(d) = item["description"].as_str() { if !d.is_empty() { lines.push(Line::from(Span::styled(" WHY", Style::default().fg(TEXT_MUTED).add_modifier(Modifier::BOLD)))); for l in d.lines().take(3) { lines.push(Line::from(Span::styled(format!(" {}", l), Style::default().fg(TEXT_MUTED)))); } lines.push(Line::from("")); } }
            lines.push(Line::from(vec![Span::styled(" Branch   ", Style::default().fg(TEXT_MUTED)), Span::styled(item["source_branch"].as_str().unwrap_or("").to_string(), Style::default().fg(ACCENT))]));
            lines.push(Line::from(vec![Span::styled(" Repo     ", Style::default().fg(TEXT_MUTED)), Span::raw(item["repo_name"].as_str().unwrap_or("").to_string())]));
            let (a, r) = (item["thread_count_active"].as_i64().unwrap_or(0), item["thread_count_resolved"].as_i64().unwrap_or(0));
            if a > 0 || r > 0 { lines.push(Line::from(vec![Span::styled(" Threads  ", Style::default().fg(TEXT_MUTED)), Span::styled(format!("{} active", a), Style::default().fg(if a > 0 { ORANGE } else { TEXT_MUTED })), Span::styled(format!("  {} resolved", r), Style::default().fg(TEXT_MUTED))])); }
            lines.push(Line::from(""));
            if let Some(revs) = item["reviewers"].as_str() {
                let parsed: Vec<serde_json::Value> = serde_json::from_str(revs).unwrap_or_default();
                let people: Vec<&serde_json::Value> = parsed.iter().filter(|r| !r["name"].as_str().unwrap_or("").starts_with("[TEAM")).collect();
                if !people.is_empty() { lines.push(Line::from(Span::styled(" REVIEWERS", Style::default().fg(TEXT_MUTED).add_modifier(Modifier::BOLD)))); for rv in &people { let v = rv["vote"].as_i64().unwrap_or(0); let (b, c) = match v { 10 => (" ✓ Approved", GREEN), 5 => (" ~ Approved", GREEN), -5 => (" ⏳ Waiting", ORANGE), -10 => (" ✗ Rejected", RED), _ => (" · No vote", TEXT_MUTED) }; lines.push(Line::from(vec![Span::styled(format!("   {}", rv["name"].as_str().unwrap_or("")), Style::default().fg(TEXT)), Span::styled(b, Style::default().fg(c))])); } }
            }
            if let Some(url) = item["url"].as_str() { lines.push(Line::from("")); lines.push(Line::from(Span::styled(format!(" {}", url), Style::default().fg(ACCENT)))); }
        }
        Tab::Branches => {
            lines.push(Line::from(Span::styled(format!(" {}", item["branch_name"].as_str().unwrap_or("")), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))));
            if item["is_worktree"].as_i64() == Some(1) { lines.push(Line::from(Span::styled(" ⬡ worktree", Style::default().fg(ORANGE)))); }
            lines.push(Line::from("")); lines.push(Line::from(vec![Span::styled(" Repo   ", Style::default().fg(TEXT_MUTED)), Span::raw(item["repo_name"].as_str().unwrap_or("").to_string())]));
            lines.push(Line::from("")); lines.push(Line::from(Span::styled(" LAST COMMIT", Style::default().fg(TEXT_MUTED).add_modifier(Modifier::BOLD))));
            lines.push(Line::from(Span::styled(format!("   {}", item["last_commit_hash"].as_str().unwrap_or("")), Style::default().fg(ACCENT))));
            lines.push(Line::from(Span::styled(format!("   {}", item["last_commit_msg"].as_str().unwrap_or("")), Style::default().fg(TEXT))));
            lines.push(Line::from(Span::styled(format!("   {}", ago(item["last_commit_date"].as_str().unwrap_or(""))), Style::default().fg(TEXT_MUTED))));
        }
        Tab::Builds => {
            let res = item["result"].as_str().unwrap_or(""); let (b, c) = match res { "succeeded" => ("✓ SUCCEEDED", GREEN), "failed" => ("✗ FAILED", RED), "canceled" => ("⊘ CANCELED", TEXT_MUTED), _ => (res, TEXT_MUTED) };
            lines.push(Line::from(vec![Span::styled(format!(" {} ", b), Style::default().fg(c).add_modifier(Modifier::BOLD)), Span::styled(format!("  {}", item["build_number"].as_str().unwrap_or("")), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))]));
            lines.push(Line::from("")); lines.push(Line::from(vec![Span::styled(" Pipeline  ", Style::default().fg(TEXT_MUTED)), Span::raw(item["pipeline_name"].as_str().unwrap_or("").to_string())]));
            lines.push(Line::from(vec![Span::styled(" Branch    ", Style::default().fg(TEXT_MUTED)), Span::styled(item["source_branch"].as_str().unwrap_or("").to_string(), Style::default().fg(ACCENT))]));
            if let Some(by) = item["requested_by"].as_str() { if !by.is_empty() { lines.push(Line::from(vec![Span::styled(" Started   ", Style::default().fg(TEXT_MUTED)), Span::raw(by.to_string())])); } }
            lines.push(Line::from(vec![Span::styled(" Duration  ", Style::default().fg(TEXT_MUTED)), Span::raw(dur(item["start_time"].as_str().unwrap_or(""), item["finish_time"].as_str().unwrap_or("")))]));
            lines.push(Line::from(vec![Span::styled(" Age       ", Style::default().fg(TEXT_MUTED)), Span::raw(ago(item["start_time"].as_str().unwrap_or("")))]));
            if let Some(url) = item["url"].as_str() { lines.push(Line::from("")); lines.push(Line::from(Span::styled(format!(" {}", url), Style::default().fg(ACCENT)))); }
        }
        Tab::Board => {
            let cc = match item["board_column"].as_str().unwrap_or("") { "inbox" => TEXT_MUTED, "today" => ORANGE, "in_progress" => ACCENT, "to_be_released" => PURPLE, "done" => GREEN, _ => TEXT_MUTED };
            lines.push(Line::from(Span::styled(format!(" {}", item["title"].as_str().unwrap_or("")), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))));
            lines.push(Line::from(vec![Span::styled(" Column   ", Style::default().fg(TEXT_MUTED)), Span::styled(item["board_column"].as_str().unwrap_or("").replace('_', " "), Style::default().fg(cc))]));
            if let Some(pr) = item["pr_id"].as_i64() { lines.push(Line::from(vec![Span::styled(" PR       ", Style::default().fg(TEXT_MUTED)), Span::styled(format!("#{}", pr), Style::default().fg(ACCENT))])); }
            if let Some(br) = item["branch"].as_str() { if !br.is_empty() { lines.push(Line::from(vec![Span::styled(" Branch   ", Style::default().fg(TEXT_MUTED)), Span::styled(br.to_string(), Style::default().fg(ACCENT))])); } }
            if let Some(d) = item["description"].as_str() { if !d.is_empty() { lines.push(Line::from("")); lines.push(Line::from(Span::styled(format!(" {}", d), Style::default().fg(TEXT_MUTED)))); } }
        }
    }
    let title = match TABS[app.tab] { Tab::Prs => " PR Detail ", Tab::Branches => " Branch ", Tab::Builds => " Build ", Tab::Board => " Task " };
    let block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(BORDER)).style(Style::default().bg(BG_SURFACE)).title(title).title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block), area);
}

fn draw_footer(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let s = app.last_refresh.elapsed().as_secs();
    let st = if s < 60 { format!("{}s", s) } else if s < 3600 { format!("{}m", s/60) } else { format!("{}h", s/3600) };
    let line = Line::from(vec![
        Span::styled(format!(" ↻ {} ", st), Style::default().fg(TEXT_MUTED)), Span::styled("│ ", Style::default().fg(BORDER)),
        Span::styled("↑↓ ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("nav  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Tab ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("switch  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Enter ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("detail  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("r ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("refresh  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("1-4 ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("tabs  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("q ", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)), Span::styled("quit", Style::default().fg(TEXT_MUTED)),
    ]);
    f.render_widget(Paragraph::new(line).block(Block::default().borders(Borders::TOP).border_type(BorderType::Rounded).border_style(Style::default().fg(BORDER)).style(Style::default().bg(BG_SURFACE))), area);
}

pub fn run_tui() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = App::new();

    loop {
        terminal.draw(|f| draw(f, &mut app))?;
        if event::poll(Duration::from_millis(100))? {
            let ev = event::read()?;
            // Drain any queued events (Windows can buffer Press+Repeat pairs)
            while event::poll(Duration::from_millis(0))? {
                let _ = event::read()?;
            }
            if let Event::Key(KeyEvent { code, modifiers, kind, .. }) = ev {
                if kind != KeyEventKind::Press { continue; }
                match code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Tab | KeyCode::Right => app.next_tab(),
                    KeyCode::BackTab | KeyCode::Left => app.prev_tab(),
                    KeyCode::Down | KeyCode::Char('j') => app.down(),
                    KeyCode::Up | KeyCode::Char('k') => app.up(),
                    KeyCode::Enter | KeyCode::Char('l') => app.detail = !app.detail,
                    KeyCode::Char('h') => app.detail = false,
                    KeyCode::Char('r') => app.load(),
                    KeyCode::Char('1') => app.set_tab(0),
                    KeyCode::Char('2') => app.set_tab(1),
                    KeyCode::Char('3') => app.set_tab(2),
                    KeyCode::Char('4') => app.set_tab(3),
                    _ => {}
                }
            }
        }
    }
    terminal::disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}
