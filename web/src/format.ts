/** Number formatting helpers shared by every panel. */

export function hex(value: number, digits = 4): string {
  return value.toString(16).toUpperCase().padStart(digits, '0');
}

export function hexByte(value: number): string {
  return hex(value, 2);
}

export function hexAddress(value: number, digits = 5): string {
  return hex(value, digits);
}

export function decimal(value: number): string {
  return value.toString(10);
}

export function bytesToAscii(bytes: number[]): string {
  return bytes
    .map((byte) => (byte >= 0x20 && byte <= 0x7e ? String.fromCharCode(byte) : '.'))
    .join('');
}

/** Hex bytes separated by spaces, the one formatter used by every panel. */
export function hexBytes(bytes: ArrayLike<number>): string {
  return Array.from(bytes, hexByte).join(' ');
}
