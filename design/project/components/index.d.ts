import type * as React from 'react';

export type Tone = 'accent' | 'book';
export interface Track { id: string; title: string; artist: string; album: string; duration: number; codec?: string; detail?: string; src?: string; seed?: string; chapter?: string }
export interface Mark { time: number; kind?: 'chapter' | 'bookmark' }

export interface IconProps { name: string; size?: number; label?: string; className?: string }
export declare function Icon(props: IconProps): React.ReactElement;

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> { variant?: 'primary' | 'secondary' | 'ghost'; tone?: Tone; size?: 'sm' | 'md'; icon?: string }
export declare function Button(props: ButtonProps): React.ReactElement;

export interface IconButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> { icon: string; label: string; size?: 'sm' | 'md' | 'lg'; variant?: 'play' | 'solid'; tone?: Tone; active?: boolean; iconSize?: number; badge?: string | number }
export declare function IconButton(props: IconButtonProps): React.ReactElement;

export interface ToggleProps { label: string; description?: string; checked: boolean; onChange: (checked: boolean) => void; tone?: Tone; disabled?: boolean }
export declare function Toggle(props: ToggleProps): React.ReactElement;

export interface SegmentedProps<V = string> { label: string; options: { value: V; label: string; icon?: string }[]; value: V | null; onChange: (value: V) => void; className?: string }
export declare function Segmented<V = string>(props: SegmentedProps<V>): React.ReactElement;

export interface SliderProps { label: string; value: number; onChange: (value: number, how: 'drag' | 'key') => void; onCommit?: (value: number) => void; step?: number; tone?: Tone; marks?: { at: number; kind?: 'chapter' | 'bookmark' }[]; buffered?: number; tip?: (value: number) => string; valueText?: (value: number) => string; className?: string }
export declare function Slider(props: SliderProps): React.ReactElement;

export interface SeekBarProps { position: number; duration: number; onSeek: (seconds: number) => void; marks?: Mark[]; buffered?: number; tone?: Tone; label?: string; className?: string }
export declare function SeekBar(props: SeekBarProps): React.ReactElement;

export interface VolumeProps { value: number; onChange: (value: number) => void; muted?: boolean; onMute?: (muted: boolean) => void }
export declare function Volume(props: VolumeProps): React.ReactElement;

export interface PlayerBarProps {
  track?: Partial<Track>; mode?: 'music' | 'book'; playing: boolean; onPlayPause: () => void;
  position: number; duration: number; onSeek: (seconds: number) => void; marks?: Mark[];
  onPrev?: () => void; onNext?: () => void; shuffle?: boolean; onShuffle?: (on: boolean) => void; repeat?: 'off' | 'all' | 'one'; onRepeat?: (mode: 'off' | 'all' | 'one') => void;
  liked?: boolean; onLike?: (liked: boolean) => void; volume: number; onVolume: (v: number) => void; muted?: boolean; onMute?: (muted: boolean) => void;
  onQueue?: () => void; onEq?: () => void; onExpand?: () => void;
  /** book mode */ skip?: number; onSkip?: (deltaSeconds: number) => void; speed?: number; onSpeed?: (speed: number) => void; sleep?: string | null; onSleep?: () => void; onBookmark?: () => void;
}
export declare function PlayerBar(props: PlayerBarProps): React.ReactElement;

export interface SpectrumProps { playing?: boolean; bars?: number; height?: number; variant?: 'auto' | 'bars' | 'segments' | 'peaks' | 'line' | 'rain' | 'mirror'; className?: string }
export declare function Spectrum(props: SpectrumProps): React.ReactElement;

export interface EqualizerProps { gains: number[]; onChange: (gains: number[]) => void; enabled?: boolean; onToggle?: (on: boolean) => void }
export declare function Equalizer(props: EqualizerProps): React.ReactElement;

export interface ArtProps { title?: string; seed?: string; src?: string; size?: 'sm' | 'md' | 'lg' | number; alt?: string; className?: string }
export declare function Art(props: ArtProps): React.ReactElement;

export interface AlbumTileProps { title: string; artist?: string; year?: number; src?: string; seed?: string; size?: ArtProps['size']; playing?: boolean; onPlay?: () => void }
export declare function AlbumTile(props: AlbumTileProps): React.ReactElement;

export interface TrackRowProps { track: Track; index: number; current?: boolean; playing?: boolean; selected?: boolean; liked?: boolean; compact?: boolean; onPlay?: () => void; onSelect?: () => void; onLike?: (liked: boolean) => void }
export declare function TrackRow(props: TrackRowProps): React.ReactElement;

export interface TrackGroupHeader { header: string; meta?: string }
export interface TrackListProps { tracks: (Track | TrackGroupHeader)[]; /** rows enter in a stagger; false turns it off */ enter?: boolean; currentId?: string; playing?: boolean; selectedId?: string; liked?: Record<string, boolean>; compact?: boolean; label?: string; onPlay?: (id: string) => void; onSelect?: (id: string) => void; onLike?: (id: string, liked: boolean) => void }
export declare function TrackList(props: TrackListProps): React.ReactElement;

export interface FormatBadgeProps { codec: string; detail?: string; kind?: 'lossless' | 'lossy' | 'book'; title?: string }
export declare function FormatBadge(props: FormatBadgeProps): React.ReactElement;

export interface NavItem { id: string; label: string; icon: string; group: 'library' | 'books'; count?: string | number }
export interface SidebarProps { active: string; onSelect: (id: string) => void; items?: NavItem[]; search?: React.ReactNode }
export declare function Sidebar(props: SidebarProps): React.ReactElement;

export interface SearchFieldProps { value: string; onChange: (value: string) => void; placeholder?: string; shortcut?: string; label?: string; style?: React.CSSProperties }
export declare function SearchField(props: SearchFieldProps): React.ReactElement;

export interface BookCardProps { title: string; author: string; narrator?: string; progress: number; left: number; status?: 'reading' | 'new' | 'finished'; src?: string; seed?: string; onResume?: () => void }
export declare function BookCard(props: BookCardProps): React.ReactElement;

export interface BookPlayerProps {
  book: { title: string; author: string; narrator?: string; src?: string; seed?: string }; chapter: { title: string; index: number; count: number };
  position: number; duration: number; chapterStart: number; chapterPosition: number; chapterDuration: number;
  playing: boolean; onPlayPause: () => void; skip?: number; onSkip?: (deltaSeconds: number) => void; onSeek?: (seconds: number, scope: 'chapter' | 'book') => void;
  speed?: number; onSpeed?: (speed: number) => void; sleep?: 'off' | 15 | 30 | 60 | 'chapter'; onSleep?: (value: 'off' | 15 | 30 | 60 | 'chapter') => void;
  scope?: 'chapter' | 'book'; onScope?: (scope: 'chapter' | 'book') => void; marks?: Mark[]; onBookmark?: () => void;
}
export declare function BookPlayer(props: BookPlayerProps): React.ReactElement;

export interface ChapterListProps { chapters: { title: string; duration: number }[]; current: number; position?: number; onSelect?: (index: number) => void }
export declare function ChapterList(props: ChapterListProps): React.ReactElement;

export interface BookmarkItemProps { time: number; chapter: string; note?: string; when?: string; onJump?: () => void; onMore?: () => void }
export declare function BookmarkItem(props: BookmarkItemProps): React.ReactElement;

export interface ThemeInfo { id: string; name: string; kanji: string; room: string }
export interface Point { x: number; y: number }
export interface ThemePickerProps { value: string; onChange: (id: string, at: Point) => void; onPreview?: (id: string | null) => void; themes?: ThemeInfo[] }
export declare function ThemePicker(props: ThemePickerProps): React.ReactElement;

export interface WaveSeekProps { peaks: number[]; position: number; duration: number; onSeek: (seconds: number) => void; marks?: Mark[]; tone?: Tone; height?: number; label?: string; className?: string }
export declare function WaveSeek(props: WaveSeekProps): React.ReactElement;

export interface SceneProps { playing?: boolean; tint?: string; as?: string; role?: string; label?: string; className?: string; style?: React.CSSProperties; children?: React.ReactNode }
export declare function Scene(props: SceneProps): React.ReactElement;
/** Text that arrives in the theme's way (`--og-title-fx`): decrypts in Netrunner, types out in Hi-Fi, plain elsewhere. */
export interface FxTextProps { children?: string; as?: string; className?: string; title?: string; style?: React.CSSProperties }
export declare function FxText(props: FxTextProps): React.ReactElement;

export interface InstallerOptions { startMenu?: boolean; desktop?: boolean; associate?: boolean; allUsers?: boolean; openMusic?: boolean }
export interface InstallerProps {
  step: 'welcome' | 'options' | 'installing' | 'done'; progress?: number; theme?: string; options?: InstallerOptions; path?: string;
  onInstall?: () => void; onOptions?: () => void; onBack?: () => void; onOption?: (key: keyof InstallerOptions, value: boolean) => void;
  onTheme?: (id: string, at: Point) => void; onBrowse?: () => void; onLaunch?: () => void; onClose?: () => void; style?: React.CSSProperties;
}
export declare function Installer(props: InstallerProps): React.ReactElement;

export interface LogoProps { size?: number; wordmark?: boolean; kanji?: boolean; className?: string }
export declare function Logo(props: LogoProps): React.ReactElement;

declare global {
  interface Window {
    Ongaku: {
      Icon: typeof Icon; Button: typeof Button; IconButton: typeof IconButton; Toggle: typeof Toggle; Segmented: typeof Segmented; Slider: typeof Slider;
      SeekBar: typeof SeekBar; Volume: typeof Volume; PlayerBar: typeof PlayerBar; Spectrum: typeof Spectrum; Equalizer: typeof Equalizer; Art: typeof Art;
      AlbumTile: typeof AlbumTile; TrackRow: typeof TrackRow; TrackList: typeof TrackList; FormatBadge: typeof FormatBadge; Sidebar: typeof Sidebar;
      SearchField: typeof SearchField; BookCard: typeof BookCard; BookPlayer: typeof BookPlayer; ChapterList: typeof ChapterList; BookmarkItem: typeof BookmarkItem;
      ThemePicker: typeof ThemePicker; WaveSeek: typeof WaveSeek; Logo: typeof Logo; Scene: typeof Scene; Installer: typeof Installer; FxText: typeof FxText;
      /** Switch theme, revealing the new one in its own way (`--og-switch`) from `at`. `apply` must change the theme synchronously. */ switchTheme: (apply: () => void, at?: Point) => void; artTint: (title: string) => string;
      icons: string[]; themes: ThemeInfo[]; nav: NavItem[]; eqPresets: Record<string, number[]>; speeds: number[];
      format: { time: (sec: number) => string; left: (sec: number) => string; speed: (x: number) => string };
      demo: { tracks: Track[]; albums: { title: string; artist: string; year: number }[]; books: BookCardProps[]; chapters: { title: string; duration: number }[]; peaks: number[]; deck: (Track | TrackGroupHeader)[] };
    };
  }
}
