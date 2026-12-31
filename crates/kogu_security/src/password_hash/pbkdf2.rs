//! PBKDF2 with a way to stop. RFC 8018, 5.2, defines the function.

use hmac::{
    Hmac, KeyInit,
    digest::{FixedOutput, Update},
};
use kogu_tool::{Control, Problem, Progress, format};
use sha2::{Sha256, Sha512};

use super::settings::{Pbkdf2Hash, not_valid};

/// The number of iterations between two checks for a cancellation. They need some 20
/// milliseconds in a build for the development.
const CHECK_INTERVAL: u32 = 10_000;

/// Calculates `length` bytes for a password.
///
/// # Errors
///
/// Returns a problem if the number of iterations is zero, or if the user cancels the tool.
pub fn calculate(
    hash: Pbkdf2Hash,
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    length: usize,
    control: &Control,
) -> Result<Vec<u8>, Problem> {
    let calculate = match hash {
        Pbkdf2Hash::Sha256 => blocks::<Hmac<Sha256>>,
        Pbkdf2Hash::Sha512 => blocks::<Hmac<Sha512>>,
    };
    calculate(password, salt, iterations, length, control)
}

fn blocks<H: KeyInit + Update + FixedOutput + Clone>(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    length: usize,
    control: &Control,
) -> Result<Vec<u8>, Problem> {
    if iterations == 0 {
        return Err(not_valid());
    }
    let start = H::new_from_slice(password).map_err(|_| not_valid())?;
    let amount = length.div_ceil(H::output_size());
    let total = u64::from(iterations) * amount as u64;
    let mut done = 0;
    let mut result = Vec::with_capacity(amount * H::output_size());
    for number in (1_u32..).take(amount) {
        let mut hmac = start.clone();
        hmac.update(salt);
        hmac.update(&number.to_be_bytes());
        let mut last = hmac.finalize_fixed();
        let mut block = last.clone();
        for iteration in 1..iterations {
            if iteration % CHECK_INTERVAL == 0 {
                control.check()?;
                done += u64::from(CHECK_INTERVAL);
                control.report(Progress {
                    done,
                    total: Some(total),
                    text: format!("{} iterations", format::number(done)),
                });
            }
            let mut hmac = start.clone();
            hmac.update(&last);
            last = hmac.finalize_fixed();
            for (byte, other) in block.iter_mut().zip(&last) {
                *byte ^= *other;
            }
        }
        control.check()?;
        done = u64::from(iterations) * u64::from(number);
        result.extend_from_slice(&block);
    }
    result.truncate(length);
    Ok(result)
}
