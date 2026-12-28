use wda_core::Image;

// Every distance in the hunts is measured in a window this high, from its middle across and its
// top down. The scope keeps its shape and grows with the window's height.
pub const HEIGHT: f64 = 1369.0;
pub const MIDDLE: (f64, f64) = (1280.0, 684.5);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    pub red: i32,
    pub green: i32,
    pub blue: i32,
}

impl Rgb {
    const OUTSIDE: Self = Self {
        red: 0,
        green: 255,
        blue: 0,
    };

    pub fn brightest(self) -> i32 {
        self.red.max(self.green).max(self.blue)
    }

    pub fn spread(self) -> i32 {
        self.brightest() - self.red.min(self.green).min(self.blue)
    }
}

pub struct View<'frame> {
    pub frame: &'frame Image,
    pub scale: f64,
}

impl<'frame> View<'frame> {
    pub fn new(frame: &'frame Image) -> Self {
        Self {
            frame,
            scale: f64::from(frame.height) / HEIGHT,
        }
    }

    pub fn width(&self) -> f64 {
        f64::from(self.frame.width) / self.scale
    }

    pub fn pixel(&self, x: f64, y: f64) -> Rgb {
        let (x, y) = (x.round(), y.round());
        let inside = |at: f64, size: u32| at >= 0.0 && at < f64::from(size);
        if !inside(x, self.frame.width) || !inside(y, self.frame.height) {
            return Rgb::OUTSIDE;
        }
        let [blue, green, red, _] = self.frame.pixel(x as u32, y as u32).map(i32::from);
        Rgb { red, green, blue }
    }

    pub fn pixels(&self, x: f64, y: f64) -> (f64, f64) {
        (
            f64::from(self.frame.width) / 2.0 + (x - MIDDLE.0) * self.scale,
            y * self.scale,
        )
    }

    pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - f64::from(self.frame.width) / 2.0) / self.scale + MIDDLE.0,
            y / self.scale,
        )
    }

    pub fn at(&self, x: f64, y: f64) -> Rgb {
        let (x, y) = self.pixels(x, y);
        self.pixel(x, y)
    }
}
