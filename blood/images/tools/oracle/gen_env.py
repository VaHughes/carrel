"""Environments for `choice`: gen_env.py OUT SEED COUNT. One to a line, its
settings held apart by the byte 0x1F: first each value alone, then mixtures."""
import random
import sys
out, seed, count = sys.argv[1:4]
r = random.Random('env' + seed)
V = {
    'TERM': ['', 'xterm', 'xterm-256color', 'xterm-kitty', 'xterm-ghostty', 'tmux', 'tmux-256color', 'tmuxed', 'screen', 'screen-256color', 'foot', 'mlterm', 'yaft-256color', 'alacritty', 'linux', 'dumb', 'TMUX', 'contour'],
    'TERM_PROGRAM': ['', 'tmux', 'tmuxinator', 'iTerm.app', 'iTerm', 'iTerm2', 'xiTerm', 'WezTerm', 'wezterm', 'mintty', 'vscode', 'Tabby', 'Hyper', 'rio', 'Bobcat', 'WarpTerminal', 'ghostty', 'kitty', 'Apple_Terminal', 'Konsole', 'my mintty 3'],
    'LC_TERMINAL': ['', 'iTerm2', 'iTerm', 'xiTerm2', 'WezTerm', 'none'],
    'KITTY_WINDOW_ID': ['', '1'],
    'WEZTERM_EXECUTABLE': ['', '/usr/bin/wezterm'],
    'ITERM_SESSION_ID': ['', 'w0t0p0:1'],
    'KONSOLE_VERSION': ['', '210400', '220370'],
    'TMUX': ['', '/tmp/tmux-1000/default,1,0'],
    'VTE_VERSION': ['7600'],
    'COLORTERM': ['truecolor'],
}
lines = [''] + [f'{k}={v}' for k, vs in V.items() for v in vs]
for _ in range(int(count) - len(lines)):
    some = [k for k in V if r.random() < 0.45]
    lines.append('\x1f'.join(f'{k}={r.choice(V[k])}' for k in some))
open(out, 'w').write('\n'.join(lines) + '\n')
