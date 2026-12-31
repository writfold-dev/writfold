//! Deterministic zero-PTY virtual ANSI terminal interpreter (`VtLineSim`).

use unicode_width::UnicodeWidthChar;

#[derive(Clone, Debug)]
pub(crate) struct VtLineSim {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    grid: Vec<Vec<char>>,
    cur_row: usize,
    cur_col: usize,
    saved: Option<(usize, usize)>,
    pub(crate) alt_active: bool,
    main_snapshot: Option<(Vec<Vec<char>>, usize, usize)>,
    pub(crate) cursor_visible: bool,
    pub(crate) cursor_style: u16,
    sync_depth: i32,
    pub(crate) sync_begins: usize,
    pub(crate) sync_ends: usize,
    sync_underflow: bool,
    pub(crate) color_sgr_count: usize,
    scrollback: Vec<String>,
}

impl VtLineSim {
    pub(crate) fn new(cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        Self {
            cols,
            rows,
            grid: vec![vec![' '; cols]; rows],
            cur_row: 0,
            cur_col: 0,
            saved: None,
            alt_active: false,
            main_snapshot: None,
            cursor_visible: true,
            cursor_style: 0,
            sync_depth: 0,
            sync_begins: 0,
            sync_ends: 0,
            sync_underflow: false,
            color_sgr_count: 0,
            scrollback: Vec::new(),
        }
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0_usize;
        while i < chars.len() {
            match chars[i] {
                '\x1b' => i = self.consume_escape(&chars, i + 1),
                '\r' => {
                    self.cur_col = 0;
                    i += 1;
                }
                '\n' => {
                    self.advance_line();
                    i += 1;
                }
                '\x08' => {
                    self.cur_col = self.cur_col.saturating_sub(1);
                    i += 1;
                }
                ch if ch.is_control() => i += 1,
                ch => {
                    self.put_char(ch);
                    i += 1;
                }
            }
        }
    }

    fn consume_escape(&mut self, chars: &[char], idx: usize) -> usize {
        let Some(&next) = chars.get(idx) else {
            return idx;
        };
        match next {
            '[' => {
                let start = idx + 1;
                let mut i = start;
                while i < chars.len() && !('@'..='~').contains(&chars[i]) {
                    i += 1;
                }
                if i < chars.len() {
                    let params: String = chars[start..i].iter().collect();
                    self.apply_csi(&params, chars[i]);
                    return i + 1;
                }
                i
            }
            '7' => {
                self.saved = Some((self.cur_row, self.cur_col));
                idx + 1
            }
            '8' => {
                if let Some((r, c)) = self.saved {
                    self.cur_row = r.min(self.rows.saturating_sub(1));
                    self.cur_col = c.min(self.cols.saturating_sub(1));
                }
                idx + 1
            }
            _ => idx + 1,
        }
    }

    fn advance_line(&mut self) {
        if self.cur_row + 1 < self.rows {
            self.cur_row += 1;
        } else if !self.grid.is_empty() {
            let evicted = self.grid.remove(0);
            if !self.alt_active {
                let text: String = evicted.into_iter().filter(|&c| c != '\0').collect();
                self.scrollback.push(text.trim_end().to_owned());
            }
            self.grid.push(vec![' '; self.cols]);
        }
    }

    fn put_char(&mut self, ch: char) {
        let w = ch.width().unwrap_or(0);
        if w == 0 {
            return;
        }
        if self.cur_col >= self.cols || (w == 2 && self.cur_col + 1 >= self.cols) {
            if self.cur_col < self.cols
                && let Some(row) = self.grid.get_mut(self.cur_row)
            {
                row[self.cur_col] = ' ';
            }
            self.cur_col = 0;
            self.advance_line();
        }
        if let Some(row) = self.grid.get_mut(self.cur_row) {
            if row.get(self.cur_col) == Some(&'\0') && self.cur_col > 0 {
                row[self.cur_col - 1] = ' ';
            }
            if let Some(cell) = row.get_mut(self.cur_col) {
                *cell = ch;
            }
            if w == 2 && self.cur_col + 1 < self.cols {
                row[self.cur_col + 1] = '\0';
            }
        }
        self.cur_col = self.cur_col.saturating_add(w);
    }

    fn apply_private_csi(&mut self, private: &str, final_ch: char) {
        for tok in private.split(';') {
            match (tok.parse::<u16>().unwrap_or(0), final_ch) {
                (2026, 'h') => {
                    self.sync_depth += 1;
                    self.sync_begins += 1;
                }
                (2026, 'l') => {
                    self.sync_depth -= 1;
                    self.sync_ends += 1;
                    if self.sync_depth < 0 {
                        self.sync_underflow = true;
                    }
                }
                (1049, 'h') if !self.alt_active => {
                    self.main_snapshot = Some((self.grid.clone(), self.cur_row, self.cur_col));
                    self.grid = vec![vec![' '; self.cols]; self.rows];
                    (self.cur_row, self.cur_col, self.alt_active) = (0, 0, true);
                }
                (1049, 'l') if self.alt_active => {
                    if let Some((grid, r, c)) = self.main_snapshot.take() {
                        (self.grid, self.cur_row, self.cur_col) = (grid, r, c);
                    }
                    self.alt_active = false;
                }
                (25, 'h') => self.cursor_visible = true,
                (25, 'l') => self.cursor_visible = false,
                _ => {}
            }
        }
    }

    fn apply_erase_line(&mut self, mode: usize) {
        let Some(row) = self.grid.get_mut(self.cur_row) else {
            return;
        };
        match mode {
            0 => row[self.cur_col.min(self.cols)..].fill(' '),
            1 => {
                let end = (self.cur_col + 1).min(self.cols);
                row[..end].fill(' ');
            }
            2 => row.fill(' '),
            _ => {}
        }
    }

    fn apply_erase_display(&mut self, mode: usize) {
        match mode {
            0 => {
                self.apply_erase_line(0);
                for r in (self.cur_row + 1)..self.rows {
                    if let Some(row) = self.grid.get_mut(r) {
                        row.fill(' ');
                    }
                }
            }
            1 => {
                for r in 0..self.cur_row {
                    if let Some(row) = self.grid.get_mut(r) {
                        row.fill(' ');
                    }
                }
                self.apply_erase_line(1);
            }
            2 => {
                for row in &mut self.grid {
                    row.fill(' ');
                }
            }
            _ => {}
        }
    }

    fn apply_csi(&mut self, params: &str, final_ch: char) {
        if let Some(private) = params.strip_prefix('?') {
            self.apply_private_csi(private, final_ch);
            return;
        }
        if let Some(style_str) = params.strip_suffix(' ')
            && final_ch == 'q'
        {
            self.cursor_style = style_str.parse().unwrap_or(0);
            return;
        }
        let nums: Vec<usize> = if params.is_empty() {
            Vec::new()
        } else {
            params.split(';').map(|s| s.parse().unwrap_or(0)).collect()
        };
        let (n1, n2) = (
            nums.first().copied().unwrap_or(0),
            nums.get(1).copied().unwrap_or(0),
        );
        match final_ch {
            'A' => self.cur_row = self.cur_row.saturating_sub(n1.max(1)),
            'B' => self.cur_row = self.cur_row.saturating_add(n1.max(1)).min(self.rows - 1),
            'C' => self.cur_col = self.cur_col.saturating_add(n1.max(1)).min(self.cols - 1),
            'D' => self.cur_col = self.cur_col.saturating_sub(n1.max(1)),
            'G' => self.cur_col = n1.max(1).saturating_sub(1).min(self.cols - 1),
            'H' | 'f' => {
                self.cur_row = n1.max(1).saturating_sub(1).min(self.rows - 1);
                self.cur_col = n2.max(1).saturating_sub(1).min(self.cols - 1);
            }
            'K' => self.apply_erase_line(n1),
            'J' => self.apply_erase_display(n1),
            's' => self.saved = Some((self.cur_row, self.cur_col)),
            'u' => {
                if let Some((r, c)) = self.saved {
                    self.cur_row = r.min(self.rows - 1);
                    self.cur_col = c.min(self.cols - 1);
                }
            }
            'm' => {
                for &code in &nums {
                    if (30..=38).contains(&code)
                        || (40..=48).contains(&code)
                        || (90..=97).contains(&code)
                        || (100..=107).contains(&code)
                    {
                        self.color_sgr_count += 1;
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn row_text(&self, row: usize) -> String {
        self.grid
            .get(row)
            .map(|cells| {
                let s: String = cells.iter().copied().filter(|&c| c != '\0').collect();
                s.trim_end().to_owned()
            })
            .unwrap_or_default()
    }

    pub(crate) fn screen_rows(&self) -> Vec<String> {
        (0..self.rows).map(|r| self.row_text(r)).collect()
    }

    pub(crate) fn cursor(&self) -> (usize, usize) {
        (self.cur_row, self.cur_col)
    }

    pub(crate) fn assert_sync_balanced(&self) {
        assert!(!self.sync_underflow, "DECSET 2026 underflow detected");
        assert_eq!(self.sync_depth, 0, "unbalanced DECSET 2026 depth");
        assert_eq!(self.sync_begins, self.sync_ends, "mismatched DECSET 2026");
    }
}
