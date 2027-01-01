//! [`Transform`] for primitives and parts. A part moves its items and its
//! library link together, so a linked copy can still be redrawn.

use super::*;

impl Transform for Primitive {
    fn move_by(&mut self, d: Pt) {
        for p in &mut self.points {
            *p += d;
        }
    }

    fn rotate(&mut self, a: f64, about: Pt) {
        for p in &mut self.points {
            *p = p.rotated(a, about);
        }
        match self.kind {
            PrimitiveKind::Text | PrimitiveKind::NetLabel => self.angle -= a,
            PrimitiveKind::Pin => self.angle += a,
            _ => {}
        }
    }

    fn mirror(&mut self, about_x: f64) {
        for p in &mut self.points {
            *p = p.mirrored(about_x);
        }
        match self.kind {
            PrimitiveKind::Arc2pt => {
                if self.points.len() >= 3 {
                    self.points.swap(1, 2);
                }
            }
            PrimitiveKind::Text | PrimitiveKind::NetLabel => self.angle = -self.angle,
            PrimitiveKind::Pin => self.angle = std::f64::consts::PI - self.angle,
            _ => {}
        }
    }
}

impl Transform for Part {
    fn move_by(&mut self, d: Pt) {
        for item in &mut self.items {
            item.move_by(d);
        }
        if let Some(link) = &mut self.link {
            link.move_by(d);
        }
        if let Some(link) = self
            .exploded_from
            .as_mut()
            .and_then(|origin| origin.link.as_mut())
        {
            link.move_by(d);
        }
        for member in &mut self.grouped_from {
            member.move_by(d);
        }
        if let Some(member) = &mut self.block {
            member.offset += d;
        }
    }

    fn rotate(&mut self, a: f64, about: Pt) {
        for item in &mut self.items {
            item.rotate(a, about);
        }
        if let Some(link) = &mut self.link {
            link.rotate(a, about);
        }
        if let Some(link) = self
            .exploded_from
            .as_mut()
            .and_then(|origin| origin.link.as_mut())
        {
            link.rotate(a, about);
        }
        for member in &mut self.grouped_from {
            member.rotate(a, about);
        }
    }

    fn mirror(&mut self, about_x: f64) {
        for item in &mut self.items {
            item.mirror(about_x);
        }
        if let Some(link) = &mut self.link {
            link.mirror(about_x);
        }
        if let Some(link) = self
            .exploded_from
            .as_mut()
            .and_then(|origin| origin.link.as_mut())
        {
            link.mirror(about_x);
        }
        for member in &mut self.grouped_from {
            member.mirror(about_x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotating_a_pin_turns_its_direction() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(-20.0, 0.0)]);
        pin.radius = 10.0;
        pin.rotate(std::f64::consts::FRAC_PI_2, Pt::ORIGIN);
        assert!((pin.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((pin.points[0].x - 0.0).abs() < 1e-12);
        assert!((pin.points[0].y + 20.0).abs() < 1e-12);
    }

    #[test]
    fn mirroring_a_pin_flips_its_direction() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(20.0, 0.0)]);
        pin.radius = 10.0;
        pin.mirror(0.0);
        assert!((pin.angle - std::f64::consts::PI).abs() < 1e-12);
        assert!((pin.points[0].x + 20.0).abs() < 1e-12);
    }
}
