pub fn multiplier(value: f64) -> String {
    if value > 0. && value < 0.000001 || value >= 1000. {
        let exponential = format!("{value:.2e}");
        let (mantissa, power) = exponential.split_once('e').unwrap_or((&exponential, "0"));
        let exponent = power.parse::<i32>().unwrap_or(0);
        return format!("{mantissa}e{exponent:+}x");
    }
    format!("{value:.6}x")
}
