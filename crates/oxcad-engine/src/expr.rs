use oxcad_model::{BinaryOp, Diagnostic, Expr, ExprKind, ExprPoint, Param, Point2};
use std::collections::HashMap;

/// Values of the parameters.
pub(crate) struct Values(HashMap<String, f64>);

impl Values {
    /// A parameter can only use the ones above it, so there is no cycle.
    pub fn new(params: &[Param]) -> Result<Self, Diagnostic> {
        let mut values = Values(HashMap::new());
        for param in params {
            let value = values.eval(&param.value)?;
            values.0.insert(param.name.clone(), value);
        }
        Ok(values)
    }

    pub fn eval(&self, expr: &Expr) -> Result<f64, Diagnostic> {
        let value = match &expr.kind {
            ExprKind::Number(value) => *value,
            ExprKind::Param(name) => *self.0.get(name).ok_or_else(|| {
                Diagnostic::new("E0201", format!("unknown parameter `{name}`"), expr.span.clone())
                    .with_hint("a parameter must be defined in `params`, above its first use")
            })?,
            ExprKind::Neg(value) => -self.eval(value)?,
            ExprKind::Binary(op, left, right) => {
                let (left, right) = (self.eval(left)?, self.eval(right)?);
                match op {
                    BinaryOp::Add => left + right,
                    BinaryOp::Sub => left - right,
                    BinaryOp::Mul => left * right,
                    BinaryOp::Div => left / right,
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(Diagnostic::new("E0202", "this calculation has no finite result", expr.span.clone()))
        }
    }

    /// A length that must be greater than zero.
    pub fn positive(&self, name: &str, expr: &Expr) -> Result<f64, Diagnostic> {
        let value = self.eval(expr)?;
        if value > 0. {
            Ok(value)
        } else {
            Err(Diagnostic::new("E0203", format!("{name} must be greater than 0, it is {value}"), expr.span.clone()))
        }
    }

    pub fn point(&self, [x, y]: &ExprPoint) -> Result<Point2, Diagnostic> {
        Ok([self.eval(x)?, self.eval(y)?])
    }
}
