import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { hex, hexBytes } from '../format';

type Props = {
  value: number;
  width: 8 | 16 | 20;
  label: string;
  address?: boolean;
  original?: string;
  wordValue?: number;
  children: ReactNode;
};

type Placement = { top: number; left: number; below: boolean };

const MARGIN = 8;

/** A deliberately explicit value popover; it never opens a workspace panel. */
export function ValueInspector({
  value,
  width,
  label,
  address = false,
  original,
  wordValue,
  children,
}: Props) {
  const [open, setOpen] = useState(false);
  const [placement, setPlacement] = useState<Placement | null>(null);
  const root = useRef<HTMLSpanElement>(null);
  const popover = useRef<HTMLSpanElement>(null);

  // Position against the viewport so a scrolling panel can never clip the card.
  const place = useCallback(() => {
    const anchor = root.current?.getBoundingClientRect();
    if (!anchor) return;
    const box = popover.current?.getBoundingClientRect();
    const cardWidth = box?.width ?? 256;
    const cardHeight = box?.height ?? 180;
    const left = Math.max(MARGIN, Math.min(anchor.left, window.innerWidth - cardWidth - MARGIN));
    const below =
      anchor.bottom + cardHeight + MARGIN <= window.innerHeight ||
      anchor.top - cardHeight - MARGIN < MARGIN;
    const top = below
      ? Math.min(anchor.bottom + 6, window.innerHeight - cardHeight - MARGIN)
      : Math.max(MARGIN, anchor.top - cardHeight - 6);
    setPlacement({ top, left, below });
  }, []);

  useLayoutEffect(() => {
    if (!open) {
      setPlacement(null);
      return;
    }
    place();
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  }, [open, place]);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', key);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('keydown', key);
    };
  }, [open]);

  const modulus = 2 ** width;
  const unsigned = ((value % modulus) + modulus) % modulus;
  const signed = unsigned >= modulus / 2 ? unsigned - modulus : unsigned;
  const binary = unsigned
    .toString(2)
    .padStart(width, '0')
    .replace(/(.{4})(?=.)/g, '$1 ');
  const digits = Math.ceil(width / 4);
  // Little-endian bytes, printed low byte first.
  const little = Array.from(
    { length: Math.ceil(width / 8) },
    (_, index) => Math.floor(unsigned / 2 ** (8 * index)) % 256,
  );
  return (
    <span ref={root} className="value-anchor">
      <button
        type="button"
        className="value-trigger"
        aria-label={`Inspect ${label}`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {children}
      </button>
      {open && (
        <span
          ref={popover}
          className={`value-popover ${placement?.below === false ? 'above' : ''}`}
          role="dialog"
          aria-label={`${label} value`}
          style={{
            top: placement?.top ?? 0,
            left: placement?.left ?? 0,
            visibility: placement ? 'visible' : 'hidden',
          }}
        >
          <strong>{label}</strong>
          <span>Original: {original ?? value}</span>
          <span>Width: {width} bits</span>
          <span>Unsigned: {unsigned}</span>
          {!address && <span>Signed: {signed}</span>}
          <span>Binary: {binary}</span>
          <span>Hex: {hex(unsigned, digits)}</span>
          <span>Little-endian: {hexBytes(little)}</span>
          <button
            type="button"
            className="btn tiny"
            onClick={() => void navigator.clipboard?.writeText(String(unsigned))}
          >
            Copy decimal
          </button>
          {wordValue !== undefined && (
            <ValueInspector value={wordValue} width={16} label={`Little-endian word at ${label}`}>
              Inspect little-endian word
            </ValueInspector>
          )}
        </span>
      )}
    </span>
  );
}
