# Changelog

## Unreleased

- **Carry on where you left off**: Melo opens with the queue from last time, shuffled order and
  all, paused at the same second. Nothing plays until you press play. Together rooms aren't
  kept: the queue from before the room comes back. Settings, Playback can turn this off.
- **Keep playing similar songs**: when your queue is about to end, Melo adds songs like your last
  one below it, under their own heading. Keep the ones you want, or switch it off in the queue
  or in Settings, Playback.
- **Like songs**: a heart on every YouTube Music song, saved to your account. It is in the player
  bar, the song view, song rows and right-click menus, and on the F key. Taking a song out of
  Liked songs can be undone, also with Ctrl+Z. If YouTube Music doesn't save it, Melo says so.
- **Playlists**: add a song to one of your YouTube Music playlists from its right-click menu,
  the player bar, the song view or the queue, or make a new playlist for it. Your own playlists
  can be renamed and deleted, and songs taken out of them, with a few seconds to undo that.
- **Big playlists**: Play and Shuffle now take in the whole playlist, up to 10,000 songs, and
  start at once while the rest loads. Find a song in a playlist (Ctrl+Shift+F), sort by title,
  artist, album or length, and play just what you found. Lists of thousands scroll smoothly.
  A song that is in a playlist twice plays twice.
- **No internet**: a song that can't be fetched stays paused at its place, instead of Melo
  skipping through the whole queue.
- **Files that are gone** are skipped, and the queue says which.
- **Signing in to YouTube Music**: the sign-in window no longer says it is Edge on Windows on
  every computer, which is likely why Google turned some people away. If Google still refuses,
  Melo says so, and offers to try again or carry on without an account.
- **Songs made for kids play again**, without signing in, and so does anything else that needs
  YouTube's TV app. These take about five seconds to start, since YouTube holds them back at first.
- **Signing in to YouTube Music on a Mac** works: Melo no longer stays "Not signed in" after
  Google accepts.
- **Sound after connecting earbuds** or switching speakers comes back where Windows used to
  refuse to open the new device for a while.
- **Dropdowns in Settings** open at their button in Liquid Glass, and no longer push the window
  sideways.

## 1.0.0-beta.3

**Looks**

- **Styles**: Melo, Liquid Glass, Dot and Neo Brutalism, picked apart from the theme, and the
  start of a **theme store**.
- **Pick your own accent**, the app's font, and the interface's size. Motion can be Full,
  Calm or Off. Settings has a search box.
- **Song view**: a vinyl record, a cassette or a dot display in place of the cover, and
  backdrops behind it.

**Lyrics**

- **Words fill as they are sung**, with a look for each style, and colours you can pick. Most
  songs have no timing for single words, so there the fill is an estimate.
- **Fix them**: move a song's lyrics earlier or later, tap when a line starts, pick other
  lyrics, or load an .lrc file.
- **Latin letters** for Hindi, Punjabi, Korean and other scripts, under each line or instead of it.
- **Desktop lyrics**: the line being sung, floating over your other windows. Ctrl+Alt+L locks
  them in place, so clicks go through, and unlocks them.
- **Share lyrics as a picture**.
- **More songs have timed lyrics**, from NetEase Cloud Music. Melo sends it the song's name
  and artist; turn it off in Settings, Backup and updates.

**Also new**

- **Mini-player styles**: Bar, Card, Record and Lyrics.

**Fixed**

- Melo could ask Spotify for your playlists over a hundred times a second while offline.
- Home and other pages load by themselves once the network is back.
- Sound carries on when the audio device changes.
- Songs wrongly shown as instrumental, covers that did not load, and download percentages
  that stayed on a song after its download failed.

**Please try**: desktop lyrics and the mini-player on macOS, Linux and with several screens.
They have only been tried on Windows with one.

## 1.0.0-beta.2

- **Melo's own icon**: the app, its installers and the taskbar now show the mint M on
  black, as in Melo for Android, instead of the purple placeholder note.

## 1.0.0-beta.1

The first beta of Melo for Windows, macOS and Linux, for testers on the private beta.

- **Private beta and updates**: testers join the private beta in Settings, About with the
  code they were given in the Melo Discord, and Melo brings them each new beta, then the
  stable release once it passes the betas. Melo looks for updates at start and every six
  hours, can go back to the stable version from a beta, and shows what's new once after an
  update.
- **Melo's look**: black and near-black surfaces, white controls and the mint M, as in Melo
  for Android. Light, Dark and Black themes all follow it; "Colour from the cover" still
  tints the app when it's on.
- **A new window layout**: a sidebar that folds to icons (Ctrl+B, or on its own in a narrow
  window) and can be dragged wider; a top bar with Back, Forward and the search field; and
  one side panel with Queue and Lyrics tabs that can be dragged wider and floats over the
  page in a narrow window. Melo remembers the sizes.
- **Back and Forward** through the screens and pages you opened, with Alt+Left and
  Alt+Right or the mouse's side buttons. Alt+1, 2 and 3 open Home, Search and Library.
- **Command palette**: Ctrl+K finds anything Melo can do, or searches for what you typed.
- **Melo's own title bar** across the top of the window: the mark, the sidebar button,
  Back and Forward, the search field and the mini-player on the left; commands, history,
  your account, a menu of the rest and the window buttons on the right. Drag it to move
  the window and double-click it to maximize. macOS keeps its own window buttons.
- **Pins**: pin albums, artists and playlists from YouTube Music, Spotify or this computer
  to the sidebar. Click one to open it, drag them into order, right-click to unpin.
- **Right-click menus** on songs, albums, artists and playlists: play next, add to queue,
  start a radio, download, go to the artist or album, copy the link, pin.
- **A new Home**: a greeting and mood chips; the dial with Speed Dial (your pins first),
  Artists and Mixes in two rows of tiles, Deal again and I'm feeling lucky; Jump back in
  with Liked songs and the songs you played last; Quick picks in columns; YouTube Music's
  shelves with arrows and Show all; then your Spotify playlists and the albums on this
  computer.
- **Now Playing, redone**: a solid dark view over the page area with the cover, title and
  artist on the left and the lyrics on the right, the line being sung brightest and its
  sung words lit in the cover's colour. Full screen takes the whole screen with only the
  cover and the lyrics; Esc or the same button leaves it.
- Melo keeps a log of what you play, on this computer only, for Home's Jump back in.
- **Fixed**: seeking into the last seconds of a YouTube song started it over while the time
  stayed past the end, and a click on the progress bar that didn't move it left the time
  stuck for every song after. A seek at or past the end now moves on to the next song.
- **Your music**: folders on this computer, with tags, covers and gapless albums.
- **YouTube Music**: search, Home, artist and album pages, radios, and your library once
  you sign in.
- **Spotify**: sign in with a code by email to play your liked songs and playlists. Each
  song plays from its match on YouTube Music.
- **Sound**: a ten-band equalizer with presets, crossfade, volume normalizing and
  bit-perfect output.
- **Lyrics**: synced lyrics beside the player or full screen.
- **Downloads and offline mode**: keep songs, albums and playlists for listening without
  the network.
- **Melo Together**: rooms where phones and computers play the same song at the same moment.
- **Scrobbling** to Last.fm, Libre.fm and ListenBrainz.
- **Add-ons**: search add-on servers, and play YouTube Music and Spotify songs from an
  add-on that holds the same recording, often lossless.
- **Backups** that Melo for Android can restore, and the other way round.
- **Mini-player**, global hotkeys, a tray icon, media keys and Discord presence.
- **Looks**: light, dark and black themes, colour from the cover, and the Glass and Frost
  styles.
- **Languages**: English, German, Spanish, French, Italian and Brazilian Portuguese.
- **Packages**: Windows installer, macOS app, deb, rpm, AppImage, Flatpak and winget.
