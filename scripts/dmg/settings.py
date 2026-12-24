# The window of the .dmg, for dmgbuild (scripts/build-macos.sh). Positions match the arrow that
# scripts/draw-images.py puts on the background.
app = defines['app']  # noqa: F821

files = [app]
symlinks = {'Applications': '/Applications'}
background = defines['background']  # noqa: F821
format = 'UDZO'

default_view = 'icon-view'
window_rect = ((200, 140), (640, 400))
icon_size = 112
text_size = 13
icon_locations = {'We1ssConnect.app': (170, 180), 'Applications': (470, 180)}
show_status_bar = show_tab_view = show_toolbar = show_pathbar = show_sidebar = False
