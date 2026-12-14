// Lucide icons only. Each name maps to one meaning across the app.
import {
  Bot, Check, ChevronDown, ChevronLeft, ChevronRight, ChevronsUpDown, Circle, CircleAlert, CircleCheck, Copy,
  CornerDownRight, Dices, Download, Ellipsis, ExternalLink, Eye, EyeOff, FileText, Fingerprint, Folder, Hand, KeyRound,
  Keyboard, LoaderCircle, Lock, Monitor, Moon, Paintbrush, PenLine, Plus, Puzzle, RotateCcw, RotateCw, Search, Settings, Star, Sun, Trash2, Upload, User, X,
  type LucideIcon,
} from "lucide-react";

const ICONS = {
  search: Search, lock: Lock, updown: ChevronsUpDown, down: ChevronDown, right: ChevronRight, left: ChevronLeft,
  folder: Folder, plus: Plus, key: KeyRound, user: User, bot: Bot, ext: Puzzle, copy: Copy, eye: Eye, eyeoff: EyeOff,
  more: Ellipsis, x: X, check: Check, checkc: CircleCheck, circle: Circle, alert: CircleAlert, loader: LoaderCircle,
  hand: Hand, file: FileText, finger: Fingerprint, download: Download, openext: ExternalLink, keyboard: Keyboard,
  monitor: Monitor, settings: Settings, star: Star, inherit: CornerDownRight, reload: RotateCw, pen: PenLine,
  sun: Sun, moon: Moon, brush: Paintbrush, upload: Upload, reset: RotateCcw, trash: Trash2, dice: Dices,
} satisfies Record<string, LucideIcon>;

export type IconName = keyof typeof ICONS;

const SIZE_CLASS = { 14: "ic s", 16: "ic", 20: "ic l" } as const;

export function Icon({ name, size = 16 }: { name: IconName; size?: 14 | 16 | 20 }) {
  const C = ICONS[name];
  return <C className={SIZE_CLASS[size]} size={size} strokeWidth={1.75} aria-hidden="true" focusable="false" />;
}
