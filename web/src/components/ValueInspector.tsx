import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';

type Props = {
  value: number;
  width: 8 | 16 | 20;
  label: string;
  address?: boolean;
  original?: string;
  wordValue?: number;
  resolveWordValue?: () => number | undefined;
  wordNote?: string;
  children: ReactNode;
};

type Placement = { top: number; left: number; below: boolean };

const MARGIN = 8;
const POPOVER_ATTR = 'data-value-popover-ancestors';

const AncestorPopoversContext = createContext<string[]>([]);

/** A deliberately explicit value popover; portaled to document.body so parent opacity/overflow never affect it. */
export function ValueInspector({
  value,
  width,
  label,
  address = false,
  original,
  wordValue,
  resolveWordValue,
  wordNote,
  children,
}: Props) {
  const [open, setOpen] = useState(false);
  const [lazyWord, setLazyWord] = useState<number | undefined>(undefined);
  const [placement, setPlacement] = useState<Placement | null>(null);
  const root = useRef<HTMLSpanElement>(null);
  const popover = useRef<HTMLSpanElement>(null);
  const id = useId();
  const ancestors = useContext(AncestorPopoversContext);
  const nextAncestors = useMemo(() => [...ancestors, id], [ancestors, id]);
  const ancestorList = nextAncestors.join(' ');

  // Position against the viewport so a scrolling panel can never clip the card.
  const place = useCallback(() => {
    const anchor = root.current?.getBoundingClientRect();
    if (!anchor) return;
    const box = popover.current?.getBoundingClientRect();
    const maxWidth = Math.max(0, window.innerWidth - MARGIN * 2);
    const maxHeight = Math.max(0, window.innerHeight - MARGIN * 2);
    const cardWidth = Math.min(box?.width || 256, maxWidth);
    const cardHeight = Math.min(box?.height || 180, maxHeight);
    const left = Math.max(MARGIN, Math.min(anchor.left, window.innerWidth - cardWidth - MARGIN));
    const below = anchor.bottom + cardHeight + MARGIN <= window.innerHeight
      || anchor.top - cardHeight - MARGIN < MARGIN;
    const top = below
      ? Math.max(MARGIN, Math.min(anchor.bottom + 6, window.innerHeight - cardHeight - MARGIN))
      : Math.max(MARGIN, anchor.top - cardHeight - 6);
    setPlacement({ top, left, below });
  }, []);

  useLayoutEffect(() => {
    if (!open) { setPlacement(null); return; }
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
      const target = event.target as Node | null;
      if (!target) return;
      if (root.current?.contains(target) || popover.current?.contains(target)) return;
      const host = target instanceof Element ? target.closest(`[${POPOVER_ATTR}]`) : null;
      const hostChain = host?.getAttribute(POPOVER_ATTR)?.split(' ') ?? [];
      if (hostChain.includes(id)) return;
      setOpen(false);
    };
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      const hasOpenChild = Array.from(document.querySelectorAll(`[${POPOVER_ATTR}]`)).some(
        element => element !== popover.current
          && (element.getAttribute(POPOVER_ATTR)?.split(' ') ?? []).includes(id),
      );
      if (!hasOpenChild) setOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', key);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('keydown', key);
    };
  }, [open, id]);

  const toggle = () => {
    if (!open && wordValue === undefined && resolveWordValue) {
      setLazyWord(resolveWordValue());
    } else if (open) {
      setLazyWord(undefined);
    }
    setOpen(!open);
  };

  const activeWord = wordValue !== undefined ? wordValue : lazyWord;
  const modulus = 2 ** width;
  const unsigned = ((value % modulus) + modulus) % modulus;
  const signed = unsigned >= modulus / 2 ? unsigned - modulus : unsigned;
  const binary = unsigned.toString(2).padStart(width, '0').replace(/(.{4})(?=.)/g, '$1 ');
  const hex = unsigned.toString(16).toUpperCase().padStart(Math.ceil(width / 4), '0');
  const little = Array.from(
    { length: Math.ceil(width / 8) },
    (_, index) => Math.floor(unsigned / (2 ** (8 * index))) % 256,
  )
    .map(byte => byte.toString(16).toUpperCase().padStart(2, '0'))
    .join(' ');

  const dialog = open && (
    <AncestorPopoversContext.Provider value={nextAncestors}>
      <span
        ref={popover}
        className={`value-popover ${placement?.below === false ? 'above' : ''}`}
        role="dialog"
        aria-label={`${label} value`}
        data-value-popover-ancestors={ancestorList}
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
        <span>Hex: {hex}</span>
        <span>Little-endian: {little}</span>
        {wordNote && <span className="value-note">{wordNote}</span>}
        <button
          type="button"
          className="btn tiny"
          onClick={() => void navigator.clipboard?.writeText(String(unsigned))}
        >
          Copy decimal
        </button>
        {activeWord !== undefined && (
          <ValueInspector
            value={activeWord}
            width={16}
            label={`Little-endian word at ${label}`}
            wordNote={wordNote}
          >
            Inspect little-endian word
          </ValueInspector>
        )}
      </span>
    </AncestorPopoversContext.Provider>
  );

  return (
    <span ref={root} className="value-anchor">
      <button
        type="button"
        className="value-trigger"
        aria-label={`Inspect ${label}`}
        aria-expanded={open}
        onClick={toggle}
      >
        {children}
      </button>
      {dialog ? createPortal(dialog, document.body) : null}
    </span>
  );
}
