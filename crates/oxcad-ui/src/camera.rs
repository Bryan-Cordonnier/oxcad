//! Orthographic camera turning around the part, Z up. Screen positions are in points from the middle of the view,
//! x to the right and y down.

use oxcad_model::{Frame, Point2};

pub type Vec3 = [f32; 3];

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Point shown in the middle of the view.
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// Millimetres per point of the screen.
    pub scale: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { target: [0.; 3], yaw: -0.95, pitch: 0.5, scale: 1. }
    }
}

impl Camera {
    /// Unit vectors to the right, up, and towards the eye.
    pub fn axes(&self) -> [Vec3; 3] {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        [[-sy, cy, 0.], [-sp * cy, -sp * sy, cp], [cp * cy, cp * sy, sp]]
    }

    /// Screen position, then distance towards the eye.
    pub fn project(&self, p: Vec3) -> Vec3 {
        let [right, up, eye] = self.axes();
        let d = std::array::from_fn(|i| p[i] - self.target[i]);
        [dot(d, right) / self.scale, -dot(d, up) / self.scale, dot(d, eye)]
    }

    /// Turns to look straight at a plane, x to the right. The x axis of a sketch is always level.
    pub fn face(&mut self, frame: &Frame) {
        let [x, normal] = [frame.x, frame.normal].map(|v| v.map(|c| c as f32));
        self.yaw = (-x[0]).atan2(x[1]);
        self.pitch = normal[2].atan2(normal[0].hypot(normal[1]));
    }

    /// Screen moves for one millimetre along the axes of a plane.
    fn steps(&self, frame: &Frame) -> [[f64; 2]; 2] {
        let [right, up, _] = self.axes();
        let scale = f64::from(self.scale);
        [frame.x, frame.y].map(|axis| {
            let axis = axis.map(|c| c as f32);
            [f64::from(dot(axis, right)) / scale, -f64::from(dot(axis, up)) / scale]
        })
    }

    /// Screen position of a point of a plane.
    pub fn show(&self, frame: &Frame, [u, v]: Point2) -> [f32; 2] {
        let [x, y, _] = self.project(frame.origin.map(|c| c as f32));
        let [a, b] = self.steps(frame);
        [x + (u * a[0] + v * b[0]) as f32, y + (u * a[1] + v * b[1]) as f32]
    }

    /// The point of a plane under a screen position; `None` when the plane is seen from its edge.
    pub fn point_on(&self, frame: &Frame, at: [f32; 2]) -> Option<Point2> {
        let [x, y, _] = self.project(frame.origin.map(|c| c as f32));
        let [dx, dy] = [f64::from(at[0] - x), f64::from(at[1] - y)];
        let [a, b] = self.steps(frame);
        let det = a[0] * b[1] - a[1] * b[0];
        let flat = det.abs() * f64::from(self.scale).powi(2) < 0.02;
        (!flat).then(|| [(dx * b[1] - dy * b[0]) / det, (dy * a[0] - dx * a[1]) / det])
    }

    fn slide(&mut self, x: f32, y: f32) {
        let [right, up, _] = self.axes();
        for i in 0..3 {
            self.target[i] += right[i] * x - up[i] * y;
        }
    }

    /// `pivot` stays where it is on the screen.
    pub fn orbit(&mut self, dx: f32, dy: f32, pivot: Vec3) {
        const RADIANS_PER_POINT: f32 = 0.01;
        let before = self.project(pivot);
        self.yaw = (self.yaw - dx * RADIANS_PER_POINT) % std::f32::consts::TAU;
        self.pitch = (self.pitch + dy * RADIANS_PER_POINT).clamp(-1.57, 1.57);
        let after = self.project(pivot);
        self.slide((after[0] - before[0]) * self.scale, (after[1] - before[1]) * self.scale);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.slide(-dx * self.scale, -dy * self.scale);
    }

    /// The point under the cursor `at` stays under it.
    pub fn zoom(&mut self, factor: f32, at: [f32; 2]) {
        let scale = (self.scale / factor).clamp(1e-4, 1e3);
        let change = self.scale - scale;
        self.slide(at[0] * change, at[1] * change);
        self.scale = scale;
    }

    /// Shows all the points in a view of this size, without turning.
    pub fn fit(&mut self, points: &[Vec3], size: [f32; 2]) {
        self.scale = 1.;
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points {
            let q = self.project(*p);
            for i in 0..2 {
                low[i] = low[i].min(q[i]);
                high[i] = high[i].max(q[i]);
            }
        }
        if points.is_empty() {
            return;
        }
        self.slide((low[0] + high[0]) / 2., (low[1] + high[1]) / 2.);
        const MARGIN: f32 = 1.35;
        let scale = (0..2).map(|i| (high[i] - low[i]) / size[i].max(1.)).fold(0., f32::max) * MARGIN;
        self.scale = scale.clamp(1e-4, 1e3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-3), "{a:?} {b:?}");
    }

    #[test]
    fn the_point_under_the_cursor_stays_there() {
        let mut camera = Camera { target: [3., 4., 5.], scale: 0.5, ..Camera::default() };
        let p = [10., -2., 7.];
        let [x, y, _] = camera.project(p);
        camera.zoom(1.7, [x, y]);
        near(camera.project(p), [x, y, camera.project(p)[2]]);
        camera.orbit(40., -25., p);
        near(camera.project(p), [x, y, camera.project(p)[2]]);
        camera.pan(12., 5.);
        near(camera.project(p), [x + 12., y + 5., camera.project(p)[2]]);
    }

    #[test]
    fn a_sketch_plane_is_seen_straight() {
        use oxcad_model::Plane;
        let below = Frame { origin: [1., 2., -3.], x: [1., 0., 0.], y: [0., -1., 0.], normal: [0., 0., -1.] };
        let behind = Frame { origin: [0., 40., 0.], x: [-1., 0., 0.], y: [0., 0., 1.], normal: [0., 1., 0.] };
        for frame in [Plane::XY.into(), Plane::XZ.into(), Plane::YZ.into(), below, behind] {
            let mut camera = Camera { target: [3., 4., 5.], scale: 0.5, ..Camera::default() };
            camera.face(&frame);
            let [a, b, c] = [[0., 0.], [10., 0.], [0., 10.]].map(|p| camera.show(&frame, p));
            near([b[0] - a[0], b[1] - a[1], 0.], [20., 0., 0.]);
            near([c[0] - a[0], c[1] - a[1], 0.], [0., -20., 0.]);
            // Still right once the view is turned a little.
            camera.orbit(30., 20., [0.; 3]);
            let there = camera.show(&frame, [7., -4.]);
            let q = frame.point(7., -4., 0.).map(|c| c as f32);
            near([there[0], there[1], 0.], [camera.project(q)[0], camera.project(q)[1], 0.]);
            let back = camera.point_on(&frame, there).unwrap();
            assert!((back[0] - 7.).abs() < 1e-3 && (back[1] + 4.).abs() < 1e-3, "{back:?}");
        }
        let mut camera = Camera::default();
        camera.face(&Plane::XZ.into());
        assert_eq!(camera.point_on(&Plane::XY.into(), [5., 5.]), None);
    }

    #[test]
    fn fit_centres_the_points() {
        let points = [[0., 0., 0.], [50., 20., 0.], [0., 5., 90.]];
        let mut camera = Camera::default();
        camera.fit(&points, [400., 300.]);
        let shown = points.map(|p| camera.project(p));
        assert!(shown.iter().all(|p| p[0].abs() < 200. && p[1].abs() < 150.), "{shown:?}");
        let x = shown.map(|p| p[0]);
        assert!((x.iter().copied().fold(f32::MAX, f32::min) + x.iter().copied().fold(f32::MIN, f32::max)).abs() < 1e-2);
    }
}
