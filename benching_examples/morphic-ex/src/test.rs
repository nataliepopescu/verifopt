//! Port of `samples/lib/test.mor`.

use crate::core::io::output;

pub fn test(msg: &[u8], cond: bool) {
    if !cond {
        output(b"Test failed: ");
        output(msg);
        output(b"\n");
    }
}
