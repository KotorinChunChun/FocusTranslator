// 仮想画面内の座標で計算し、確定時だけ画面原点を加える。
pub(super) struct Drag {
    start: (i32, i32),
    end: (i32, i32),
    pointer: (i32, i32),
    size: (i32, i32),
}

impl Drag {
    pub(super) fn new(start: (i32, i32), size: (i32, i32)) -> Self {
        Self {
            start,
            end: start,
            pointer: start,
            size,
        }
    }

    pub(super) fn update(&mut self, point: (i32, i32), moving: bool) {
        let (dx, dy) = (point.0 - self.pointer.0, point.1 - self.pointer.1);
        self.pointer = point;
        if moving {
            let [left, top, right, bottom] = self.bounds();
            let x = dx.clamp(-left, self.size.0 - right);
            let y = dy.clamp(-top, self.size.1 - bottom);
            self.start.0 += x;
            self.start.1 += y;
            self.end.0 += x;
            self.end.1 += y;
        } else {
            // 画面端で移動を制限してもSpace解除時に端点を飛ばさない。
            self.end.0 = (self.end.0 + dx).clamp(0, self.size.0);
            self.end.1 = (self.end.1 + dy).clamp(0, self.size.1);
        }
    }

    pub(super) fn bounds(&self) -> [i32; 4] {
        [
            self.start.0.min(self.end.0),
            self.start.1.min(self.end.1),
            self.start.0.max(self.end.0),
            self.start.1.max(self.end.1),
        ]
    }

    pub(super) fn selection(&self, (x, y): (i32, i32)) -> Option<[i32; 4]> {
        let [l, t, r, b] = self.bounds();
        (r - l >= 8 && b - t >= 8).then_some([l + x, t + y, r + x, b + y])
    }
}

#[cfg(test)]
mod tests {
    use super::Drag;

    #[test]
    fn move_resize_and_finish() {
        let mut d = Drag::new((10, 20), (300, 200));
        d.update((60, 60), false);
        d.update((85, 47), true);
        assert_eq!(d.bounds(), [35, 7, 85, 47]);
        d.update((90, 60), false);
        assert_eq!(d.selection((-300, -100)), Some([-265, -93, -210, -40]));
    }

    #[test]
    fn reverse_drag_then_release_with_space() {
        let mut d = Drag::new((80, 80), (200, 200));
        d.update((20, 40), false);
        d.update((8, 75), true);
        assert_eq!(d.selection((0, 0)), Some([8, 75, 68, 115]));
        d.update((15, 70), false);
        assert_eq!(d.bounds(), [15, 70, 68, 115]);
    }

    #[test]
    fn screen_edges_preserve_dimensions_and_release_position() {
        let mut d = Drag::new((30, 30), (100, 100));
        d.update((80, 70), false);
        d.update((0, 0), true);
        assert_eq!(d.bounds(), [0, 0, 50, 40]);
        d.update((0, 0), false);
        assert_eq!(d.bounds(), [0, 0, 50, 40]);
        d.update((99, 99), true);
        assert_eq!(d.bounds(), [50, 60, 100, 100]);
    }

    #[test]
    fn original_minimum_and_normal_drag() {
        let mut d = Drag::new((4, 4), (100, 100));
        d.update((11, 12), false);
        assert!(d.selection((0, 0)).is_none());
        d.update((12, 12), false);
        assert_eq!(d.selection((0, 0)), Some([4, 4, 12, 12]));
    }
}
