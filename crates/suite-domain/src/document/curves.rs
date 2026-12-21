use super::{Shape, ShapeKind};

type Point = [f64; 2];
type Edge = [Point; 2];

/// The analytic form of a circular drawing primitive, in view metres.
#[derive(Clone, Copy, Debug)]
pub struct Circular {
    pub center: Point,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
}

impl Circular {
    fn len(a: Point, b: Point) -> f64 {
        (a[0]-b[0]).hypot(a[1]-b[1])
    }

    pub fn from_edges(lines: &[Edge]) -> Option<Self> {
        let n = lines.len();
        if n < 2 { return None; }
        let a = lines[0][0];
        let closed = Self::len(a,lines[n-1][1]) < 1e-7;
        let sub = |b: Point| [b[0]-a[0], b[1]-a[1]];
        let [x,y] = sub(lines[if closed { n/3 } else { n/2 }][0]);
        let [u,v] = sub(if closed { lines[2*n/3][0] } else { lines[n-1][1] });
        let det = 2.*(x*v-y*u);
        if det.abs() < 1e-15 { return None; }
        let (p,q) = (x*x+y*y, u*u+v*v);
        let center = [a[0]+(p*v-q*y)/det, a[1]+(q*x-p*u)/det];
        let radius = Self::len(center,a);
        if !radius.is_finite() || radius < 1e-7 { return None; }
        let angle = |b: Point| (b[1]-center[1]).atan2(b[0]-center[0]);
        let start = angle(a);
        let mut sweep: f64 = 0.;
        let mut prev = a;
        for &[b,c] in lines {
            if Self::len(prev,b)>1e-7 || (Self::len(c,center)-radius).abs() > 2e-6 + radius*1e-6 { return None; }
            let diff = angle(c)-angle(b);
            let step = diff.sin().atan2(diff.cos());
            if step.abs()<1e-8 || step*sweep < 0. { return None; }
            sweep += step;
            prev = c;
        }
        if sweep.abs()>std::f64::consts::TAU+1e-5 { return None; }
        Some(Self { center, radius, start, sweep })
    }

    pub fn point(&self, t: f64) -> Point {
        let a = self.start + self.sweep*t;
        [self.center[0]+self.radius*a.cos(),self.center[1]+self.radius*a.sin()]
    }
}

/// Recover only densely sampled circular runs from imported linework. Explicit
/// polyline objects and linework authored in the editor bypass this inference.
pub fn imported_curves(lines: &[Edge]) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let mut i = 0;
    while i + 6 <= lines.len() {
        let Some(c) = Circular::from_edges(&lines[i..i+6]) else { i+=1; continue };
        let chord = Circular::len(lines[i][0],lines[i][1]);
        if chord > c.radius*0.53 || c.sweep.abs() < 0.03 { i+=1; continue; }
        let mut end = i;
        while end < lines.len() {
            let [a,b] = lines[end];
            if (end>i && Circular::len(lines[end-1][1],a)>1e-7)
                || (Circular::len(c.center,b)-c.radius).abs()>3e-6+c.radius*1e-5
                || (Circular::len(a,b)-chord).abs()>chord*0.01+2e-6 { break; }
            end+=1;
            if Circular::len(lines[i][0],b)<1e-7 { break; }
        }
        let count = end-i;
        if count>=6 && Circular::from_edges(&lines[i..end]).is_some() {
            let kind = if Circular::len(lines[i][0],lines[end-1][1])<1e-7 { ShapeKind::Circle } else { ShapeKind::Arc };
            shapes.push(Shape { kind, first:i, count });
            i=end;
        } else { i+=1; }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_round_objects_with_a_straight_separator() {
        let sample = |n:usize, sweep:f64| {
            let curve = Circular { center:[3.,4.],radius:0.125,start:1.,sweep };
            (0..n).map(|i| [curve.point(i as f64/n as f64),curve.point((i+1) as f64/n as f64)]).collect::<Vec<_>>()
        };
        let mut edges = sample(24,std::f64::consts::TAU);
        edges.push([[0.,0.],[1.,2.]]);
        edges.extend(sample(12,-std::f64::consts::PI));
        let found = imported_curves(&edges);
        assert_eq!(found,vec![Shape { kind:ShapeKind::Circle,first:0,count:24 },Shape {kind:ShapeKind::Arc,first:25,count:12}]);
        assert!(imported_curves(&sample(8,std::f64::consts::TAU)).is_empty());
        assert!((Circular::from_edges(&edges[25..]).unwrap().sweep+std::f64::consts::PI).abs()<1e-9);
    }
}
