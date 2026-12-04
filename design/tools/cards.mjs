// Writes project/components/<Comp>/preview.html and README.md for every component and screen.
// node design/tools/cards.mjs
import { writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'project', 'components');

const C = {
  Icon: { group: 'Foundations', height: 150, readme: `The Ongaku icon set, drawn inline so it takes \`currentColor\`.

- Provide \`name\` (one of \`Ongaku.icons\`) and optionally \`size\` (default 20) and \`label\`. With no label the icon is \`aria-hidden\`; give a label only when the icon is the only content.
- Sizes: 16 in chips and badges, 18 in the sidebar, 20 in rows, 22 in the player bar. Never scale a 24px icon above 32px.
- Transport glyphs are filled and everything else is outlined. Don't mix in icons from another set.`,
    code: `function Demo(){ return h('div',{className:'og-row',style:{color:'var(--ink-muted)',gap:14}}, O.icons.map(function(n){ return h('span',{key:n,title:n,style:{display:'inline-flex'}}, h(O.Icon,{name:n,size:22})); })); }` },

  Button: { group: 'Controls', height: 120, readme: `Text buttons for actions that need words: Resume, Add folder, Bookmark.

- \`variant\`: \`primary\` (filled), \`secondary\` (outlined, the default) or \`ghost\`. Use at most one primary per view. Set \`tone="book"\` on the audiobook side.
- Provide \`children\` (a verb first, in sentence case), and optionally \`icon\` and \`size="sm"\`.
- Icon-only actions use \`IconButton\` instead.`,
    code: `function Demo(){ return h('div',{className:'og-stack'}, h('div',{className:'og-row'}, h(O.Button,{variant:'primary',icon:'play'},'Play album'), h(O.Button,{icon:'plus'},'Add to queue'), h(O.Button,{variant:'ghost'},'Cancel'), h(O.Button,{disabled:true},'Disabled')), h('div',{className:'og-row'}, h(O.Button,{variant:'primary',tone:'book',icon:'play',size:'sm'},'Resume'), h(O.Button,{size:'sm',icon:'bookmark-add'},'Bookmark'))); }` },

  IconButton: { group: 'Controls', height: 96, readme: `A square icon button. It is the workhorse of the player bar and rows.

- Provide \`icon\` and \`label\`, which is required and becomes the tooltip and the accessible name. Pass \`active\` for toggles (shuffle, repeat, like): it sets \`aria-pressed\` and shows the accent dot.
- \`variant="play"\` is the round accent play button, one per region. \`size\` is \`sm\` (32), \`md\` (36) or \`lg\` (44, or 64 for play). \`badge\` prints a small number in the glyph, such as the skip seconds.`,
    code: `function Demo(){ var s=useState(true), on=s[0], set=s[1]; var p=useState(false); return h('div',{className:'og-row'}, h(O.IconButton,{icon:'shuffle',label:'Shuffle',active:on,onClick:function(){set(!on);}}), h(O.IconButton,{icon:'prev',label:'Previous'}), h(O.IconButton,{icon:p[0]?'pause':'play',variant:'play',label:p[0]?'Pause':'Play',onClick:function(){p[1](!p[0]);}}), h(O.IconButton,{icon:'next',label:'Next'}), h(O.IconButton,{icon:'repeat',label:'Repeat',active:false}), h(O.IconButton,{icon:'skip-back',label:'Back 30 seconds',badge:30}), h(O.IconButton,{icon:'play',variant:'play',tone:'book',size:'lg',label:'Play book'}), h(O.IconButton,{icon:'skip-fwd',label:'Forward 30 seconds',badge:30})); }` },

  Toggle: { group: 'Controls', height: 150, readme: `An on/off switch for settings that apply at once, with no Save button.

- Provide \`label\`, \`checked\` and \`onChange\`, and optionally \`description\` (one line) and \`tone="book"\`.
- The label states the "on" behaviour: "Gapless playback", not "Disable gaps".`,
    code: `function Demo(){ var a=useState(true), b=useState(false), c=useState(true); return h('div',{className:'og-stack',style:{gap:16}}, h(O.Toggle,{label:'Gapless playback',description:'Decode the next track ahead so albums flow without a gap.',checked:a[0],onChange:a[1]}), h(O.Toggle,{label:'ReplayGain',description:'Even out loudness using track gain tags.',checked:b[0],onChange:b[1]}), h(O.Toggle,{label:'Rewind 5 s on resume',tone:'book',checked:c[0],onChange:c[1]})); }` },

  Segmented: { group: 'Controls', height: 110, readme: `A small set of mutually exclusive views or modes: Grid/List, Chapter/Book, EQ presets.

- Provide \`options\` (\`[{value, label, icon?}]\`), \`value\`, \`onChange\` and \`label\`. The arrow keys move between options.
- Use 2 to 5 options. For more, use a menu.`,
    code: `function Demo(){ var a=useState('grid'), b=useState('albums'); return h('div',{className:'og-stack'}, h(O.Segmented,{label:'Layout',value:a[0],onChange:a[1],options:[{value:'grid',label:'Grid',icon:'grid'},{value:'list',label:'List',icon:'list'}]}), h(O.Segmented,{label:'Sort',value:b[0],onChange:b[1],options:[{value:'albums',label:'Album'},{value:'artist',label:'Artist'},{value:'added',label:'Date added'},{value:'year',label:'Year'}]})); }` },

  Slider: { group: 'Controls', height: 110, readme: `The horizontal slider under seek and volume. The value is 0 to 1.

- Provide \`value\`, \`onChange(v, how)\` (\`how\` is \`drag\` or \`key\`) and \`label\`. \`onCommit\` fires when a drag ends: seek there, not on every move.
- Optional: \`tip(v)\` for the hover label, \`marks\` (\`[{at, kind}]\`, where \`kind: 'bookmark'\` draws a \`book\` tick), \`buffered\`, \`step\` and \`tone\`.
- The thumb appears on hover or focus. Arrow keys step, Page Up/Down step ×4, and Home/End jump to the ends.`,
    code: `function Demo(){ var a=useState(0.35), b=useState(0.6); return h('div',{className:'og-stack',style:{maxWidth:420,gap:20,paddingTop:16}}, h(O.Slider,{label:'Example',value:a[0],onChange:a[1],tip:function(v){return Math.round(v*100)+'%';}}), h(O.Slider,{label:'Book example',tone:'book',value:b[0],onChange:b[1],marks:[{at:0.2},{at:0.45,kind:'bookmark'},{at:0.7}]})); }` },

  SeekBar: { group: 'Playback', height: 110, readme: `Time on the left, the slider, and length on the right. Clicking the length switches it to time left.

- Provide \`position\` and \`duration\` in seconds, and \`onSeek(seconds)\`. While dragging, the left time follows the thumb and the seek only happens on release.
- \`marks\`: \`[{time, kind}]\` in seconds. Chapter edges draw as \`line-strong\` ticks and \`kind: 'bookmark'\` as \`book\` ticks. Use \`tone="book"\` in books.`,
    code: `function Demo(){ var a=useState(83), b=useState(1260); return h('div',{className:'og-stack',style:{maxWidth:560,gap:18,paddingTop:16}}, h(O.SeekBar,{position:a[0],duration:221,onSeek:a[1]}), h(O.SeekBar,{position:b[0],duration:2575,tone:'book',onSeek:b[1],marks:[{time:400,kind:'bookmark'},{time:1900,kind:'bookmark'}]})); }` },

  Volume: { group: 'Playback', height: 80, readme: `The mute button and volume slider, as one unit.

- Provide \`value\` (0 to 1), \`onChange\`, \`muted\` and \`onMute\`. The icon follows the level. Muting keeps the level so unmuting restores it.
- The volume is linear on screen and mapped to a perceptual curve in the engine. The scroll wheel over it steps 2%.`,
    code: `function Demo(){ var v=useState(0.7), m=useState(false); return h('div',{style:{paddingTop:12}}, h(O.Volume,{value:v[0],onChange:v[1],muted:m[0],onMute:m[1]})); }` },

  PlayerBar: { group: 'Playback', height: 120, width: 1100, readme: `The bottom bar: what's playing, the transport and seek, then the queue, EQ and volume. It is the same in every view.

- Provide \`track\` (\`{title, artist, album, src?, seed?, chapter?}\`), \`playing\`, \`position\` and \`duration\`, plus handlers: \`onPlayPause\`, \`onSeek\`, \`onPrev\`, \`onNext\`, \`onShuffle\`, \`onRepeat\` (\`off\` → \`all\` → \`one\`), \`onLike\`, \`onVolume\`, \`onMute\`, \`onQueue\`, \`onEq\` and \`onExpand\`.
- \`mode="book"\` swaps in book controls: 30-second skips, speed, sleep and bookmark, all in the \`book\` colour. Pass \`speed\`, \`onSpeed\`, \`sleep\`, \`onSleep\`, \`onSkip\`, \`onBookmark\` and \`marks\`.
- It spans the full window width, at \`playerbar-h\` tall. Never hide it while something is loaded.`,
    code: `function Demo(){ var pl=useState(true), pos=useState(83), sh=useState(false), rp=useState('all'), lk=useState(true), v=useState(0.7), m=useState(false); var bp=useState(false), bpos=useState(1260), sp=useState(1.25), sl=useState(null);
  return h('div',{className:'og-stack',style:{gap:16}}, h(O.PlayerBar,{track:{title:'Lanterns on the Water',artist:'Hana Kurose',album:'Paper Lanterns'},playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},position:pos[0],duration:221,onSeek:pos[1],shuffle:sh[0],onShuffle:sh[1],repeat:rp[0],onRepeat:rp[1],liked:lk[0],onLike:lk[1],volume:v[0],onVolume:v[1],muted:m[0],onMute:m[1]}),
  h(O.PlayerBar,{mode:'book',track:{title:'The Cartographer\\u2019s Daughter',artist:'E. M. Hollis',chapter:'Ch. 7 The Salt Road'},playing:bp[0],onPlayPause:function(){bp[1](!bp[0]);},position:bpos[0],duration:2575,onSeek:bpos[1],onSkip:function(d){bpos[1](Math.max(0,bpos[0]+d));},speed:sp[0],onSpeed:sp[1],sleep:sl[0],onSleep:function(){sl[1](sl[0]?null:'30 m');},marks:[{time:400,kind:'bookmark'}],volume:v[0],onVolume:v[1]})); }` },

  Spectrum: { group: 'Playback', height: 300, width: 960, readme: `The visualizer, drawn on one canvas. Its default style comes from the theme's \`--og-viz\`: rounded bars in Studio and Cassette, LED segments in Hi-Fi, bars with falling peak caps in Club, a single line in Liner notes and Kissa, **rain** in Netrunner (a dense full-width strip coloured from \`accent\` through \`viz-mid\` to \`book\` across the frequencies), and **mirror** in Synthwave (glowing bars around a centre line).

- Provide \`playing\`, and optionally \`bars\` (32 for a panel, 128–192 for a full-width strip), \`height\` (px) and \`variant\` (\`auto\`, \`bars\`, \`segments\`, \`peaks\`, \`line\`, \`rain\` or \`mirror\`). In Settings the listener can choose any style for any theme, or Off.
- **The strip** is a Spectrum across the full window width, between the main area and the transport (see the Deck screen). It is on by default in the Deck layout, and optional in the Modern layout.
- In the app, feed it real FFT levels from the audio thread. The preview fakes them. It stops when the window is hidden and draws a still frame under \`prefers-reduced-motion\`. Glow (Netrunner, Synthwave) is a canvas shadow and can be turned off in Settings.`,
    code: `function Demo(){ var p=useState(true), v=useState('auto'); return h('div',{className:'og-stack'}, h('div',{className:'og-row'}, h(O.IconButton,{icon:p[0]?'pause':'play',variant:'play',label:p[0]?'Pause':'Play',onClick:function(){p[1](!p[0]);}}), h(O.Segmented,{label:'Style',value:v[0],onChange:v[1],options:['auto','bars','segments','peaks','line','rain','mirror'].map(function(x){return {value:x,label:x==='auto'?'Theme':x[0].toUpperCase()+x.slice(1)};})})), h('div',{style:{background:'var(--surface-sunken)',borderRadius:'var(--og-corner)',padding:12}}, h(O.Spectrum,{key:v[0],variant:v[0],playing:p[0],height:96,bars:v[0]==='rain'?160:40})), h('span',{className:'og-overline'},'Full-width strip'), h(O.Spectrum,{variant:'rain',playing:p[0],height:56,bars:192})); }` },

  WaveSeek: { group: 'Playback', height: 150, width: 960, readme: `A seek bar drawn as the song's waveform. The played part is in \`accent\` (\`book\` in books), the rest is in \`line-strong\`, and an \`ink\` playhead marks the position. Hovering shows the time under the pointer.

- Provide \`peaks\` (an array of 0–1 values, about 1,000 per track), \`position\`, \`duration\` and \`onSeek\`, and optionally \`marks\` (bookmarks as \`book\` ticks), \`tone\` and \`height\` (default 48).
- The engine computes peaks once, during the library scan, and stores 1 KB per track, so drawing costs nothing at play time. While a track's peaks aren't ready yet, fall back to \`SeekBar\`.
- The seek bar style (waveform or line) is a setting. The Deck layout defaults to waveform.`,
    code: `function Demo(){ var a=useState(83), b=useState(1260); return h('div',{className:'og-stack',style:{gap:20,paddingTop:20}}, h(O.WaveSeek,{peaks:O.demo.peaks,position:a[0],duration:221,onSeek:a[1]}), h(O.WaveSeek,{peaks:O.demo.peaks.slice().reverse(),position:b[0],duration:2575,onSeek:b[1],tone:'book',height:32,marks:[{time:400},{time:1900}]})); }` },

  Logo: { group: 'Foundations', height: 150, readme: `The Ongaku mark is a striped sunset sun with a play notch. It reads as a sun, a spectrum and the "O" of Ongaku all at once.

- \`Logo\` draws the mark in \`accent\`, so it follows the theme, with the wordmark in the theme's display face. Props: \`size\` (px, default 28), \`wordmark\` (default true) and \`kanji\` (adds 音楽).
- The files are in \`assets/Logos/\`: \`ongaku-mark.svg\` (one ink, \`currentColor\`) and \`ongaku-app-icon.svg\` (fixed sunset colours on a deep indigo tile, for the Windows icon, installer and taskbar).
- Don't add outlines, gradients or effects to the mark, and keep clear space of a quarter of its width around it. Below 16px, drop the play notch.`,
    code: `function Demo(){ return h('div',{className:'og-row',style:{gap:32,alignItems:'center'}}, h(O.Logo,{size:56,kanji:true}), h(O.Logo,{size:32}), h(O.Logo,{size:24,wordmark:false}), h('img',{src:'/_blob/cc3661b7e33fdc914db936696489f594',width:64,height:64,alt:'App icon'})); }` },

  Equalizer: { group: 'Playback', height: 330, readme: `A 10-band graphic EQ (31 Hz to 16 kHz, ±12 dB in 0.5 dB steps), with presets and a curve drawn through the bands.

- Provide \`gains\` (10 numbers), \`onChange(gains)\`, \`enabled\` and \`onToggle\`. Presets come from \`Ongaku.eqPresets\`. If the gains match no preset, none is selected.
- Double-click a band, or press 0 on it, to reset it. The arrow keys step 0.5 dB.
- The engine applies a matching pre-gain so boosts never clip. Show a \`danger\` "Clipping" note only if clipping still happens.`,
    code: `function Demo(){ var g=useState([4,3,2,0,-1,0,1,2,3,3]), e=useState(true); return h(O.Equalizer,{gains:g[0],onChange:g[1],enabled:e[0],onToggle:e[1]}); }` },

  Art: { group: 'Library', height: 200, readme: `Album or book art. When there is no image it draws a placeholder from the title in the theme's colours, so there is no request and nothing jumps when the real art arrives.

- Provide \`title\`, and optionally \`src\` (a thumbnail at the exact size), \`seed\` and \`size\` (\`sm\` 40, \`md\` 168, \`lg\` 320, or a number).
- Never filter or tint real art. Corners follow \`--og-corner\`, and art at 48px or smaller uses \`radius-xs\`.`,
    code: `function Demo(){ return h('div',{className:'og-row',style:{alignItems:'flex-end'}}, O.demo.albums.map(function(a){ return h(O.Art,{key:a.title,title:a.title,size:120}); }), h(O.Art,{title:'Night Freight',size:'sm'})); }` },

  AlbumTile: { group: 'Library', height: 260, readme: `One album in the grid: art with a play button on hover, the title, then the artist and year.

- Provide \`title\`, \`artist\`, \`year\` and \`onPlay\`, and optionally \`src\`, \`playing\` and \`size\`. Clicking the tile opens the album. The play button plays it without opening.
- Grids use \`art-md\` tiles with \`space-5\` gutters. Titles truncate to one line, with the full title in the tooltip.`,
    code: `function Demo(){ var p=useState(null); return h('div',{className:'og-row',style:{alignItems:'flex-start',gap:24}}, O.demo.albums.slice(0,4).map(function(a){ return h(O.AlbumTile,{key:a.title,title:a.title,artist:a.artist,year:a.year,playing:p[0]===a.title,onPlay:function(){p[1](p[0]===a.title?null:a.title);}}); })); }` },

  TrackList: { group: 'Library', height: 340, width: 1000, readme: `The song table. Its rows are fixed at \`row-h\` so the app can virtualize 100k rows.

- Provide \`tracks\` (\`[{id, title, artist, album, duration, codec?, detail?}]\`), \`currentId\`, \`playing\`, \`selectedId\` and \`liked\` (a map), plus handlers \`onPlay(id)\`, \`onSelect(id)\` and \`onLike(id, v)\`. Set \`compact\` for \`row-h-compact\`.
- Double-click or Enter plays. Hovering the number shows a play button. The playing row shows a live meter and an \`accent-ink\` title on \`accent-soft\`.
- Columns can be hidden but never wrap. Durations are right-aligned in \`time\`.`,
    code: `function Demo(){ var c=useState('t2'), p=useState(true), s=useState('t4'), l=useState({t2:true,t7:true}); return h(O.TrackList,{tracks:O.demo.tracks,currentId:c[0],playing:p[0],selectedId:s[0],liked:l[0],onPlay:function(id){ if(id===c[0]) p[1](!p[0]); else { c[1](id); p[1](true);} },onSelect:s[1],onLike:function(id,v){ var n=Object.assign({},l[0]); n[id]=v; l[1](n); }}); }` },

  TrackRow: { group: 'Library', height: 140, width: 1000, readme: `One row of the song table. Usually rendered by \`TrackList\`; use it alone for search results and the queue.

- Provide \`track\`, \`index\`, \`current\`, \`playing\`, \`selected\`, \`liked\` and \`compact\`, plus handlers \`onPlay\`, \`onSelect\` and \`onLike(v)\`.
- The grid columns are fixed: number, title, artist, album, format, time, like. Keep that order wherever rows appear.`,
    code: `function Demo(){ var p=useState(true), l=useState(true); var t=O.demo.tracks; return h('div',{className:'og-tracks'}, h(O.TrackRow,{track:t[0],index:1,current:true,playing:p[0],liked:l[0],onPlay:function(){p[1](!p[0]);},onLike:l[1]}), h(O.TrackRow,{track:t[1],index:2,selected:true}), h(O.TrackRow,{track:t[2],index:3,compact:true})); }` },

  FormatBadge: { group: 'Library', height: 80, readme: `The codec and quality of a file, in mono: \`FLAC 24/96\`, \`MP3 320k\`.

- Provide \`codec\` and \`detail\`. \`kind\` is inferred (FLAC, ALAC, WAV, AIFF, APE, WV and DSD are \`lossless\`, shown as an accent tint) and can be overridden. \`kind="book"\` is for audiobook formats.
- Badges are information, not praise. Don't add "Hi-Res" stickers.`,
    code: `function Demo(){ return h('div',{className:'og-row'}, h(O.FormatBadge,{codec:'FLAC',detail:'24/96'}), h(O.FormatBadge,{codec:'ALAC',detail:'16/44'}), h(O.FormatBadge,{codec:'MP3',detail:'320k'}), h(O.FormatBadge,{codec:'OPUS',detail:'160k'}), h(O.FormatBadge,{codec:'M4B',detail:'64k',kind:'book'})); }` },

  Sidebar: { group: 'Library', height: 560, readme: `The left navigation, with two groups: Library (accent) and Audiobooks (book). Settings sits at the bottom.

- Provide \`active\` and \`onSelect(id)\`, and optionally \`items\` (defaults to \`Ongaku.nav\`, each \`{id, label, icon, group, count?}\`) and \`search\` (an element, usually \`SearchField\`).
- It is \`sidebar-w\` wide and collapses to 64px icons when the window is narrower than 900px. Don't add more than two groups.`,
    code: `function Demo(){ var a=useState('albums'); var items=O.nav.map(function(i){ return Object.assign({},i,{count:{songs:'8,412',albums:'694',shelf:'23'}[i.id]}); }); return h('div',{style:{height:520,margin:-16}}, h(O.Sidebar,{active:a[0],onSelect:a[1],items:items})); }` },

  SearchField: { group: 'Library', height: 90, readme: `One search box for everything (songs, albums, artists, books), answering as you type.

- Provide \`value\` and \`onChange\`, and optionally \`placeholder\` and \`shortcut\` (default \`Ctrl K\`). A clear button replaces the shortcut hint while there is text.
- Results appear grouped (Songs, Albums, Artists, Audiobooks) in 16 ms from the in-memory index. Never show a spinner.`,
    code: `function Demo(){ var v=useState(''); return h('div',{style:{maxWidth:360}}, h(O.SearchField,{value:v[0],onChange:v[1]})); }` },

  BookCard: { group: 'Audiobooks', height: 300, width: 900, readme: `A book on the shelf: art, serif title, author and narrator, progress and time left, and the Resume button.

- Provide \`title\`, \`author\`, \`progress\` (0 to 1), \`left\` (seconds at 1×) and \`onResume\`, and optionally \`narrator\`, \`status\` (\`reading\`, \`new\` or \`finished\`), \`src\` and \`seed\`.
- A new book shows its length and Start. A finished book shows Finished with a check and no button. Clicking the card opens the book page.`,
    code: `function Demo(){ return h('div',{className:'og-shelf',style:{gridTemplateColumns:'1fr 1fr'}}, O.demo.books.map(function(b){ return h(O.BookCard,Object.assign({key:b.title},b)); })); }` },

  BookPlayer: { group: 'Audiobooks', height: 520, width: 1000, readme: `The audiobook hero: art, title and chapter, time left adjusted for speed, a seek bar that can follow the chapter or the whole book, 30-second skips, speed chips, the sleep timer and bookmarking.

- Provide \`book\`, \`chapter\` (\`{title, index, count}\`), \`position\` and \`duration\` (book), \`chapterPosition\`, \`chapterDuration\` and \`chapterStart\` (seconds), \`playing\`, \`speed\`, \`sleep\`, \`scope\` and \`marks\`, plus handlers \`onPlayPause\`, \`onSkip(delta)\`, \`onSeek(sec, scope)\`, \`onSpeed\`, \`onSleep\`, \`onScope\` and \`onBookmark\`.
- Everything in it is \`book\`-toned and the title is serif. The theme motif runs along its top edge.
- See the Audiobooks section for resume, sleep and bookmark behaviour.`,
    code: `function Demo(){ var pl=useState(false), cp=useState(1310), sp=useState(1.25), sl=useState('chapter'), sc=useState('chapter'); var start=14220;
  return h(O.BookPlayer,{book:{title:'The Cartographer\\u2019s Daughter',author:'E. M. Hollis',narrator:'June Okafor'},chapter:{title:'The Salt Road',index:7,count:24},position:start+cp[0],duration:41400,chapterStart:start,chapterPosition:cp[0],chapterDuration:2575,playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},onSkip:function(d){cp[1](Math.max(0,Math.min(2575,cp[0]+d)));},onSeek:function(s,scope){cp[1](scope==='chapter'?s:s-start);},speed:sp[0],onSpeed:sp[1],sleep:sl[0],onSleep:sl[1],scope:sc[0],onScope:sc[1],marks:[{time:start+420,kind:'bookmark'},{time:start+1890,kind:'bookmark'}]}); }` },

  ChapterList: { group: 'Audiobooks', height: 400, readme: `The chapters of the playing book, in the right panel. Finished chapters get a check, and the current one shows a \`book-soft\` row with its own progress and time left.

- Provide \`chapters\` (\`[{title, duration}]\`), \`current\` (index), \`position\` (seconds into the current chapter) and \`onSelect(i)\`.
- Selecting a chapter starts it from the beginning, and "Back to …" offers the old place for 10 seconds.`,
    code: `function Demo(){ var c=useState(6); return h(O.ChapterList,{chapters:O.demo.chapters,current:c[0],position:1310,onSelect:c[1]}); }` },

  BookmarkItem: { group: 'Audiobooks', height: 260, readme: `One bookmark: the time in \`book-ink\`, the chapter, the optional note in serif and when it was made.

- Provide \`time\` (seconds into the book), \`chapter\`, \`note\`, \`when\`, \`onJump\` and \`onMore\` (a menu with edit note, copy timestamp and delete).
- Clicking jumps there and starts playing. Deleting gives an Undo in place of a confirmation.`,
    code: `function Demo(){ return h('div',{className:'og-stack',style:{gap:4}}, h(O.BookmarkItem,{time:14640,chapter:'Ch. 7 \\u00b7 The Salt Road',note:'The map is read aloud before the river takes it. Come back to this.',when:'Yesterday'}), h(O.BookmarkItem,{time:16110,chapter:'Ch. 7 \\u00b7 The Salt Road',when:'2 h ago'}), h(O.BookmarkItem,{time:3020,chapter:'Ch. 2 \\u00b7 Low Tide',note:'First mention of the survey ship.',when:'3 Nov'})); }` },

  ThemePicker: { group: 'Personalize', height: 360, width: 960, readme: `The eight theme cards in Settings › Appearance. Each card renders in its own theme (\`data-theme\` on the card), so every card is a live preview.

- Provide \`value\` and \`onChange\`, and optionally \`onPreview(id | null)\` to preview a theme across the app on hover, and \`themes\` (defaults to \`Ongaku.themes\`).
- See the Themes section for what each theme changes.`,
    code: `function Demo(){ var t=useState('studio'); return h(O.ThemePicker,{value:t[0],onChange:t[1]}); }` },

  LibraryScreen: { group: 'Screens', height: 720, width: 1280, page: true, readme: `A full window, composed from the components on a \`Scene\`: the Sidebar, an album hero that fades into the scene, the TrackList on glass and the PlayerBar. Every region that holds text is glass; the scene shows in the gaps and through the glass. Play a different song to see the scene take its colour from the album.`,
    code: `function Demo(){ var a=useState('albums'), c=useState('t1'), pl=useState(true), pos=useState(83), q=useState(''), lk=useState({t1:true}), v=useState(0.7), sh=useState(false), rp=useState('off');
  var cur=O.demo.tracks.filter(function(t){return t.id===c[0];})[0];
  return h(O.Scene,{className:'og-app',playing:pl[0],tint:O.artTint(cur.album)},
    h(O.Sidebar,{active:a[0],onSelect:a[1],search:h(O.SearchField,{value:q[0],onChange:q[1]})}),
    h('main',{className:'og-view'},
      h('div',{className:'og-hero og-enter'}, h(O.Art,{title:'Paper Lanterns',size:168}), h('div',{className:'og-hero-text'}, h('span',{className:'og-overline'},'Album'), h('h1',{className:'og-view-title og-display',style:{fontSize:44,lineHeight:'48px'}},'Paper Lanterns'), h('span',{className:'og-view-sub'},'Hana Kurose \\u00b7 2024 \\u00b7 7 songs \\u00b7 28 min'), h('div',{className:'og-row',style:{marginTop:8}}, h(O.Button,{variant:'primary',icon:'play'},'Play'), h(O.Button,{icon:'shuffle'},'Shuffle'), h(O.FormatBadge,{codec:'FLAC',detail:'24/96'}))), h('div',{style:{flex:1,alignSelf:'stretch',minWidth:120}}, h(O.Spectrum,{playing:pl[0],height:120}))),
      h('div',{className:'og-panel og-enter',style:{'--i':2}}, h(O.TrackList,{tracks:O.demo.tracks,currentId:c[0],playing:pl[0],liked:lk[0],onPlay:function(id){ if(id===c[0]) pl[1](!pl[0]); else {c[1](id); pl[1](true); pos[1](0);} },onLike:function(id,val){var n=Object.assign({},lk[0]); n[id]=val; lk[1](n);}}))),
    h(O.PlayerBar,{track:cur,playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},position:pos[0],duration:cur.duration,onSeek:pos[1],liked:lk[0][c[0]],onLike:function(val){var n=Object.assign({},lk[0]); n[c[0]]=val; lk[1](n);},volume:v[0],onVolume:v[1],shuffle:sh[0],onShuffle:sh[1],repeat:rp[0],onRepeat:rp[1]})); }` },

  DeckScreen: { group: 'Screens', height: 760, width: 1280, page: true, readme: `The **Deck** layout is the classic arrangement for people who like AIMP-style players: art and now-playing details on the left, the playlist with album groups in the centre, playlist tabs on the right, a full-width visualizer strip, then big transport buttons and a waveform seek bar. It sits on the theme's \`Scene\`: in Synthwave the strip rises from a horizon over a grid floor that rolls while music plays, with the sun setting behind the playlist tabs; in Netrunner a city at night stands on the horizon in three depths, with violet smog, neon signs and a wet street under the strip. Try Next and Previous to see the art and title swap in. Layout (Deck or Modern) is a setting, independent of the theme.`,
    code: `function Demo(){ var c=useState('d2'), pl=useState(true), pos=useState(18), v=useState(1), tab=useState('City nights'), lk=useState({d1:true}), rp=useState(false), sh=useState(false);
  var cur=O.demo.deck.filter(function(t){return t.id===c[0];})[0];
  return h(O.Scene,{className:'og-deck',playing:pl[0],tint:O.artTint(cur.album)},
    h('section',{className:'og-deck-now og-enter og-swap',key:cur.id}, h(O.Logo,{size:24,kanji:true}), h(O.Art,{title:cur.album,size:252}),
      h(O.FxText,{className:'og-deck-title og-display og-ellipsis og-swap-text'},cur.title),
      h('div',{className:'og-deck-meta'}, h('span',null,h(O.Icon,{name:'mic',size:16}),cur.artist), h('span',null,h(O.Icon,{name:'disc',size:16}),cur.album), h('span',null,h(O.FormatBadge,{codec:cur.codec,detail:cur.detail}),'Stereo')),
      h(O.Volume,{value:v[0],onChange:v[1]})),
    h('section',{className:'og-deck-list og-enter',style:{'--i':2}}, h('div',{className:'og-row',style:{justifyContent:'space-between'}}, h(O.SearchField,{value:'',placeholder:'Quick search'}), h('span',{className:'og-time'},'8 songs \u00b7 33:51')),
      h(O.TrackList,{tracks:O.demo.deck,currentId:c[0],playing:pl[0],liked:lk[0],onPlay:function(id){ if(id===c[0]) pl[1](!pl[0]); else {c[1](id); pl[1](true); pos[1](0);} },onLike:function(id,val){var n=Object.assign({},lk[0]); n[id]=val; lk[1](n);}})),
    h('nav',{className:'og-deck-tabs','aria-label':'Playlists'}, ['City nights','Late drive','Focus','Kissa Sessions','Rainy day','Peak'].map(function(n,i){ return h('button',{key:n,type:'button',className:'og-deck-tab og-enter',style:{'--i':i+3},'aria-current':tab[0]===n?'true':undefined,onClick:function(){tab[1](n);}},n); })),
    h('div',{className:'og-deck-strip'}, h(O.Spectrum,{variant:'rain',bars:192,height:72,playing:pl[0]})),
    h('div',{className:'og-deck-transport'},
      h(O.IconButton,{icon:'shuffle',label:'Shuffle',active:sh[0],onClick:function(){sh[1](!sh[0]);}}), h(O.IconButton,{icon:'repeat',label:'Repeat',active:rp[0],onClick:function(){rp[1](!rp[0]);}}),
      h(O.IconButton,{icon:'prev',label:'Previous',size:'lg',onClick:function(){var ids=O.demo.deck.filter(function(t){return t.id;}); var i=ids.findIndex(function(t){return t.id===c[0];}); c[1](ids[(i+ids.length-1)%ids.length].id); pos[1](0);}}), h(O.IconButton,{icon:pl[0]?'pause':'play',variant:'play',size:'lg',label:pl[0]?'Pause':'Play',onClick:function(){pl[1](!pl[0]);}}), h(O.IconButton,{icon:'next',label:'Next',size:'lg',onClick:function(){var ids=O.demo.deck.filter(function(t){return t.id;}); var i=ids.findIndex(function(t){return t.id===c[0];}); c[1](ids[(i+1)%ids.length].id); pos[1](0);}}),
      h('div',{style:{flex:1}}, h(O.WaveSeek,{peaks:O.demo.peaks,position:pos[0],duration:cur.duration,onSeek:pos[1],height:44})),
      h(O.IconButton,{icon:'eq',label:'Equalizer'}), h(O.IconButton,{icon:'palette',label:'Themes'}))); }` },

  AudiobookScreen: { group: 'Screens', height: 900, width: 1280, page: true, readme: `The audiobook side of the app: the book player, the shelf, and the chapters and bookmarks in the right panel. Everything is book-toned.`,
    code: `function Demo(){ var a=useState('shelf'), pl=useState(true), cp=useState(1310), sp=useState(1.25), sl=useState('off'), sc=useState('chapter'), ch=useState(6), v=useState(0.7); var start=14220;
  return h(O.Scene,{className:'og-app',playing:pl[0],tint:'var(--book)',style:{minHeight:880}},
    h(O.Sidebar,{active:a[0],onSelect:a[1]}),
    h('main',{className:'og-view'},
      h('div',{className:'og-view-head'}, h('h1',{className:'og-view-title og-display'},'Audiobooks'), h('span',{className:'og-view-sub'},'23 books \\u00b7 2 in progress')),
      h('div',{className:'og-split og-enter',style:{'--i':1}},
        h('div',{className:'og-stack',style:{gap:24,minWidth:0}},
          h(O.BookPlayer,{book:{title:'The Cartographer\\u2019s Daughter',author:'E. M. Hollis',narrator:'June Okafor'},chapter:{title:O.demo.chapters[ch[0]].title,index:ch[0]+1,count:24},position:start+cp[0],duration:41400,chapterStart:start,chapterPosition:cp[0],chapterDuration:O.demo.chapters[ch[0]].duration,playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},onSkip:function(d){cp[1](Math.max(0,cp[0]+d));},onSeek:function(s,scope){cp[1](scope==='chapter'?s:s-start);},speed:sp[0],onSpeed:sp[1],sleep:sl[0],onSleep:sl[1],scope:sc[0],onScope:sc[1],marks:[{time:start+420,kind:'bookmark'}]}),
          h('span',{className:'og-overline'},'Continue listening'),
          h('div',{className:'og-shelf'}, O.demo.books.slice(1,3).map(function(b){ return h(O.BookCard,Object.assign({key:b.title},b)); }))),
        h('aside',{className:'og-panel'},
          h('div',{className:'og-panel-head'}, h('span',{className:'og-overline'},'Chapters'), h('span',{className:'og-time'},'24')),
          h(O.ChapterList,{chapters:O.demo.chapters,current:ch[0],position:cp[0],onSelect:function(i){ch[1](i); cp[1](0);}}),
          h('div',{className:'og-panel-head',style:{marginTop:12}}, h('span',{className:'og-overline'},'Bookmarks'), h(O.IconButton,{icon:'bookmark-add',label:'Add bookmark',size:'sm',tone:'book'})),
          h(O.BookmarkItem,{time:14640,chapter:'Ch. 7 \\u00b7 The Salt Road',note:'The map is read aloud before the river takes it.',when:'Yesterday'})))),
    h(O.PlayerBar,{mode:'book',track:{title:'The Cartographer\\u2019s Daughter',artist:'E. M. Hollis',chapter:'Ch. '+(ch[0]+1)+' '+O.demo.chapters[ch[0]].title},playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},position:cp[0],duration:O.demo.chapters[ch[0]].duration,onSeek:cp[1],onSkip:function(d){cp[1](Math.max(0,cp[0]+d));},speed:sp[0],onSpeed:sp[1],sleep:sl[0]!=='off'?'on':null,onSleep:function(){sl[1](sl[0]==='off'?30:'off');},volume:v[0],onVolume:v[1]})); }` },
  Scene: { group: 'Foundations', height: 520, width: 1100, readme: `The background of the whole window. Each theme paints its own scene, and every view sits on it, so the window reads as one picture rather than boxes on a pattern.

- **Studio**: a soft glow tinted by the playing album, and a faint 音 watermark. **Liner notes**: ruled paper fading down the page. **Hi-Fi**: the bloom of a fluorescent display over dot glass and scanlines, with a refresh band rolling down while playing. **Cassette**: label stripes along the top and two tape reels that turn while music plays. **Club**: two laser beams sweeping through haze. **Kissa**: warm lamplight, wood grain and steam rising while playing. **Netrunner**: a city at night on the horizon in three depths (far towers in violet smog, offices lit floor by floor, dark blocks with vertical neon signs and blinking beacons), a wet street below and fine slanted rain. **Synthwave**: a striped sun setting on the horizon, stars, and a grid floor that rolls toward you while music plays.
- Wrap the window in \`Scene\` and pass \`playing\` and \`tint\` (the playing album's colour; \`Ongaku.artTint(title)\` for placeholder art). The tint fades over 900 ms when the album changes.
- **Text never sits on the scene.** Anything with text goes on glass (\`--og-glass\`: \`surface\` at 84–92% with a background blur). Contrast is checked against glass over the brightest colour of every scene.
- Layouts place the horizon with \`--og-horizon\` and the sun with \`--og-sun-x\`. The scene is drawn once per frame behind everything and moves only while music plays. It stops when the window is hidden, and under reduced motion it is still.`,
    code: `function Demo(){ var th=useState('synthwave'), pl=useState(true); return h('div',{'data-theme':th[0]}, h(O.Scene,{playing:pl[0],style:{height:488,borderRadius:'var(--og-corner)',overflow:'hidden',padding:16,boxSizing:'border-box',display:'flex',flexDirection:'column',gap:12}},
  h('div',{className:'og-glass og-row',style:{padding:12,borderRadius:'var(--og-corner)'}}, h(O.IconButton,{icon:pl[0]?'pause':'play',variant:'play',label:pl[0]?'Pause':'Play',onClick:function(){pl[1](!pl[0]);}}), h(O.Segmented,{label:'Theme',value:th[0],onChange:function(v){O.switchTheme(function(){th[1](v);});},options:O.themes.map(function(t){return {value:t.id,label:t.name};})})),
  h('div',{className:'og-glass og-enter',key:th[0],style:{padding:16,borderRadius:'var(--og-corner)',maxWidth:360}}, h('div',{className:'og-display',style:{fontSize:24,lineHeight:'30px'}},O.themes.filter(function(t){return t.id===th[0];})[0].name), h('div',{style:{color:'var(--ink-muted)'}},O.themes.filter(function(t){return t.id===th[0];})[0].room)))); }` },

  Motion: { group: 'Foundations', height: 760, width: 1200, page: true, readme: `Motion makes Ongaku feel quick, never slow. Every animation starts on the same frame as the input, uses only transform, opacity and clip, and never blocks a click. Each theme moves in its own way (see Motion).

- **Entrances**: views, rows and panels come in with the theme's entrance (\`.og-enter\`, staggered with \`--i\`): Studio and Kissa rise, Liner notes rises slowly, Cassette pops with a spring, Club slides hard from the left, Hi-Fi flickers on like a display, Netrunner glitches in with a colour split, Synthwave scans in from the top with a flash.
- **Play** morphs its glyph and sends out a ring. **Like** pops the heart with a burst. **Selections** slide one indicator to the new item. **Album tiles** lift and glow in the album's colour. **Track changes** swap the art and titles in. **Theme changes** reveal the new theme from where you clicked.
- **Each theme does these its own way** (motion.md › Each theme's details). Netrunner titles decrypt from katakana and hovers split into RGB, Hi-Fi types titles out and its selection jumps in steps like a display, Liner notes draws ink underlines and turns the art in like a page, Cassette presses like a deck key, Club strobes and cuts, Kissa drops the record into place and lets steam rise, Synthwave flickers on like a neon tube. The theme switch itself is a page wipe, a flicker, a glitch, a scanline and so on.
- Replay the entrances, switch themes, hover rows and tiles, press buttons, like a song and skip tracks to try them all in each theme.`,
    code: `function Demo(){ var th=useState('netrunner'), k=useState(0), pl=useState(true), tr=useState(1), lk=useState({}), v=useState(0.7), seg=useState('songs');
  var tr7=O.demo.tracks, cur=tr7[tr[0]%tr7.length];
  return h('div',{'data-theme':th[0]}, h(O.Scene,{playing:pl[0],tint:O.artTint(cur.album),style:{height:'100vh',minHeight:720,display:'grid',gridTemplateRows:'auto 1fr auto',gap:16,padding:16,boxSizing:'border-box'}},
    h('div',{className:'og-glass og-row',style:{padding:12,borderRadius:'var(--og-corner)',justifyContent:'space-between'}},
      h(O.Segmented,{label:'Theme',value:th[0],onChange:function(x){O.switchTheme(function(){th[1](x);});},options:O.themes.map(function(t){return {value:t.id,label:t.name};})}),
      h(O.Button,{variant:'primary',icon:'repeat',onClick:function(){k[1](k[0]+1);}},'Replay entrances')),
    h('div',{key:th[0]+k[0],style:{display:'grid',gridTemplateColumns:'minmax(0,1.4fr) minmax(0,1fr)',gap:16,minHeight:0}},
      h('div',{className:'og-panel og-enter'}, h('div',{className:'og-panel-head'}, h('span',{className:'og-overline'},'Rows enter in a stagger'), h(O.Segmented,{label:'View',value:seg[0],onChange:seg[1],options:[{value:'songs',label:'Songs'},{value:'albums',label:'Albums'},{value:'artists',label:'Artists'}]})),
        h(O.TrackList,{tracks:tr7,currentId:cur.id,playing:pl[0],liked:lk[0],onPlay:function(id){var i=tr7.findIndex(function(t){return t.id===id;}); if(i===tr[0]%tr7.length) pl[1](!pl[0]); else {tr[1](i); pl[1](true);}},onLike:function(id,x){var n=Object.assign({},lk[0]); n[id]=x; lk[1](n);}})),
      h('div',{className:'og-panel og-enter',style:{'--i':3}}, h('span',{className:'og-overline'},'Hover the albums'), h('div',{className:'og-row',style:{gap:16,alignItems:'flex-start',padding:'8px 4px'}}, O.demo.albums.slice(0,2).map(function(a){ return h(O.AlbumTile,{key:a.title,title:a.title,artist:a.artist,year:a.year}); })))),
    h('div',{style:{borderRadius:'var(--og-corner)',overflow:'hidden'}}, h(O.PlayerBar,{track:cur,playing:pl[0],onPlayPause:function(){pl[1](!pl[0]);},position:64,duration:cur.duration,onSeek:function(){},onNext:function(){tr[1](tr[0]+1);},onPrev:function(){tr[1](tr[0]+tr7.length-1);},liked:!!lk[0][cur.id],onLike:function(x){var n=Object.assign({},lk[0]); n[cur.id]=x; lk[1](n);},volume:v[0],onVolume:v[1]})))); }` },

  Installer: { group: 'Screens', height: 540, width: 900, readme: `Setup is part of the product: it opens instantly, installs in about two seconds and animates the whole way. It is a small native window (720 × 440) on the theme's \`Scene\`.

- **Welcome**: the logo's stripes slide in from alternating sides, then the panel's lines come in with the theme's entrance. One primary button, Install. Options sits beside it. "Pick a look" re-themes the installer on the spot with the circular reveal, and the app starts in that theme.
- **Installing**: the logo is the progress meter. Its five stripes fill in turn, the percentage counts in mono, the current step swaps in below, and a rain strip plays. The scene moves while it works (the Synthwave floor rolls, the Cassette reels turn).
- **Ready**: the sun pulses once and a check pops in. Open Ongaku launches the app straight into the library.
- **Options**: install location, shortcuts, file types, and per-machine install (the only path that asks for admin).
- Props: \`step\` (\`welcome\`, \`options\`, \`installing\`, \`done\`), \`progress\` (0–1), \`theme\`, \`options\`, and handlers \`onInstall\`, \`onOptions\`, \`onBack\`, \`onOption(key, value)\`, \`onTheme(id, point)\`, \`onBrowse\`, \`onLaunch\` and \`onClose\`.
- Progress is the real copy progress, smoothed with a spring. The animation never adds time: if the copy finishes first, the meter catches up within 250 ms. Install is per user by default (\`%LOCALAPPDATA%\\\\Programs\\\\Ongaku\`), so there's no admin prompt. The uninstaller uses the same window and keeps your library and bookmarks unless you say otherwise.`,
    code: `function Demo(){ var st=useState('welcome'), pr=useState(0), th=useState('synthwave'), op=useState({desktop:false});
  React.useEffect(function(){ if(st[0]!=='installing') return; var t0=performance.now(), raf, to; function f(now){ var x=Math.min(1,(now-t0)/2200); pr[1](1-Math.pow(1-x,2)); if(x<1) raf=requestAnimationFrame(f); else to=setTimeout(function(){st[1]('done');},220); } raf=requestAnimationFrame(f); return function(){cancelAnimationFrame(raf); clearTimeout(to);}; },[st[0]]);
  return h('div',{'data-theme':th[0],style:{display:'flex',flexDirection:'column',alignItems:'center',gap:12}},
    h(O.Installer,{step:st[0],progress:pr[0],theme:th[0],options:op[0],onOption:function(key,x){var n=Object.assign({},op[0]); n[key]=x; op[1](n);},onTheme:function(id,at){O.switchTheme(function(){th[1](id);},at);},onInstall:function(){pr[1](0); st[1]('installing');},onOptions:function(){st[1]('options');},onBack:function(){st[1]('welcome');},onLaunch:function(){st[1]('welcome');},onClose:function(){st[1]('welcome');}}),
    h(O.Button,{size:'sm',variant:'ghost',icon:'repeat',onClick:function(){pr[1](0); st[1]('welcome');}},'Start over')); }` },
};

for (const [name, c] of Object.entries(C)) {
  const dir = join(root, name); mkdirSync(dir, { recursive: true });
  const attrs = [`group="${c.group}"`, `height=${c.height}`, c.width ? `width=${c.width}` : '', c.page ? 'page' : ''].filter(Boolean).join(' ');
  const pad = c.page ? '' : ' class="og-pad"';
  const html = `<!-- @dsCard ${attrs} -->
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>${name} — preview</title></head>
<body>
<div id="root"${pad}></div>
<script>
var O = window.Ongaku, h = React.createElement, useState = React.useState;
${c.code}
ReactDOM.createRoot(document.getElementById('root')).render(h(Demo));
</script>
</body>
</html>
`;
  if (/<\/script/i.test(c.code)) throw new Error(name);
  writeFileSync(join(dir, 'preview.html'), html);
  writeFileSync(join(dir, 'README.md'), `# ${name}\n\n${c.readme}\n`);
}
console.log(Object.keys(C).length, 'cards');
