# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Which drawing each icon id gets: RECIPES[family][id] is a function returning the master's
elements (or vocab.U() to copy an MIT OR Apache-2.0 upstream master unchanged).

An id that names a function in originals.py (with a trailing underscore for Python keywords and
builtins, e.g. `line_`) draws that; the tables below give the Tabler-based ones.
"""
import inspect
import os

import originals
from vocab import T, badge, U

HERE = os.path.dirname(os.path.abspath(__file__))
UPSTREAM = os.path.normpath(os.path.join(HERE, '..', '..', '..', 'crates', 'look', 'icons', 'design', 'svg'))


def t(name, **kw):
    return lambda: T(name, **kw)


def tb(name, b, pos='br', brole='a3', bside=34.0, **kw):
    return lambda: T(name, **kw) + badge(b, pos, brole, bside)


def ob(fn, b, pos='br', brole='a3', bside=32.0):
    return lambda: fn() + badge(b, pos, brole, bside)


# Display titles where the id alone reads badly.
TITLES = {}

MODEL = {}
FLAT = {}
WORKSPACE = {}
SMALL = {}


# Upstream masters marked MIT OR Apache-2.0 in ATTRIBUTION.md: copied unchanged. (insert_mesh and
# press_in_hardware are marked MIT too but share path data with brand-licensed masters, so Triya
# draws its own: originals.py.)
UPSTREAM_MIT = {
    'model': ['corner_join', 'drawing_align_annotations', 'drawing_align_views', 'drawing_auto_balloon', 'drawing_balloon', 'drawing_base_view',
              'drawing_centre_mark', 'drawing_chamfer_note', 'drawing_check', 'drawing_datum', 'drawing_detail_view', 'drawing_dimension',
              'drawing_dimension_chain', 'drawing_dimension_suggest', 'drawing_dimension_tidy', 'drawing_edit_table', 'drawing_gdt', 'drawing_hatch',
              'drawing_hole_callout', 'drawing_image', 'drawing_issue_revision', 'drawing_leader', 'drawing_model_dimensions', 'drawing_note',
              'drawing_parts_list', 'drawing_parts_renumber', 'drawing_print', 'drawing_projected_view', 'drawing_replace_model', 'drawing_resources',
              'drawing_revision', 'drawing_revision_table', 'drawing_revision_tag', 'drawing_section_view', 'drawing_sheet_sketch',
              'drawing_space_annotations', 'drawing_surface_texture', 'drawing_update', 'drawing_view_auxiliary', 'drawing_view_break',
              'drawing_view_copy_to_sheet', 'drawing_view_draft', 'drawing_view_flat_pattern', 'drawing_view_move_to_sheet', 'drawing_view_pictorial',
              'drawing_weld', 'finger_joint', 'frame_trim', 'mesh_reduce', 'morph', 'sheet_corner_butt',
              'sheet_corner_overlap', 'sheet_corner_overlap_flipped', 'tab_slot'],
    'flat': ['document_browser', 'refresh', 'swap', 'turn_around'],
}

# Interface (flat) icons: one colour (currentColor), Tabler glyphs.
FLAT.update({
    'agent_link': t('plug-connected'),
    'ambient_occlusion': t('contrast-2'),
    'assistant': t('sparkles'),
    'briefcase': t('briefcase'),
    'bug_report': t('bug'),
    'chevron': t('chevron-down'),
    'chevron_right': t('chevron-right'),
    'close': t('x'),
    'disclosure_closed': t('caret-right'),
    'disclosure_open': t('caret-down'),
    'discord': t('message-circle'),
    'display': t('device-desktop'),
    'export_tray': t('upload'),
    'eye': t('eye'),
    'find_kinds': t('list-search'),
    'fit': t('arrows-maximize'),
    'folder': t('folder'),
    'grid': t('grid-3x3'),
    'ground_shadow': t('shadow'),
    'help': t('help-circle'),
    'home': t('home'),
    'import_tray': t('download'),
    'isolate': t('focus-centered'),
    'kofi': t('coffee'),
    'link': t('link'),
    'link_broken': t('unlink'),
    'lookat': t('scan-eye'),
    'moon': t('moon'),
    'nav_settings': t('compass'),
    'orbit': t('rotate-3d'),
    'pan': t('hand-move'),
    'panel_dock_bottom': t('layout-bottombar'),
    'panel_dock_left': t('layout-sidebar'),
    'panel_dock_right': t('layout-sidebar-right'),
    'panel_float': t('app-window'),
    'panel_popout': t('external-link'),
    'panel_reset_height': t('arrow-autofit-height'),
    'perspective': t('perspective'),
    'plus': t('plus'),
    'prefs_appearance': t('palette'),
    'prefs_assistant': t('sparkles'),
    'prefs_design': t('cube'),
    'prefs_general': t('settings'),
    'prefs_graphics': t('device-desktop'),
    'prefs_layout': t('layout'),
    'prefs_mouse3d': t('rotate-3d'),
    'prefs_navigation': t('compass'),
    'prefs_pen': t('ballpen'),
    'prefs_plugins': t('puzzle'),
    'prefs_shortcuts': t('keyboard'),
    'prefs_sketch': t('pencil'),
    'prefs_tools': t('tools'),
    'redo': t('arrow-forward-up'),
    'reload': t('reload'),
    'reset': t('restore'),
    'save': t('device-floppy'),
    'select_bodies': t('box'),
    'select_components': t('components'),
    'select_faces_edges': t('vector-triangle'),
    'select_features': t('list-tree'),
    'select_parts': t('package'),
    'select_sketch': t('vector-spline'),
    'send': t('send'),
    'settings': t('settings'),
    'settings_keyboard': t('keyboard'),
    'settings_monitor': t('device-desktop'),
    'settings_mouse': t('mouse'),
    'sort_by': t('sort-descending'),
    'settings_palette': t('palette'),
    'settings_plug': t('plug'),
    'settings_profile': t('user-circle'),
    'shield': t('shield-check'),
    'spin': t('loader-2'),
    'status_pin': t('pin'),
    'stop': t('player-stop'),
    'style': t('brush'),
    'suppress': t('ban'),
    'undo': t('arrow-back-up'),
    'unisolate': t('focus'),
    'window_here': t('app-window'),
    'window_other': tb('app-window', 'arrow-up-right', brole='line'),
    'zoom': t('zoom'),
})

WORKSPACE.update({
    'ws_design': t('cube', acc=(1, 2, 3)),
    'ws_drawing': t('ruler-measure', acc=(-1, -2, -3)),
    'ws_render': t('photo', acc=(0,)),
    'ws_animate': t('movie', acc=(0,)),
})

# Model-family icons from Tabler glyphs: line art with the operative part in the accent.
MODEL.update({
    'accessibility': t('accessible', acc=(0,)),
    'activate': t('click', acc=(-1,)),
    'agent_chat': t('message-chatbot', acc=(1, 2)),
    'align': t('layout-align-left', acc=(0,)),
    'appearance': t('palette', acc=(1, 2, 3)),
    'bendtable': t('table', acc=(1, 2)),
    'camera': t('camera', acc=(1,)),
    'canvas': t('photo', acc=(1, 2)),
    'capture': t('camera-plus', acc=(-1, -2)),
    'chain': t('link', acc=(0,)),
    'checkpoint': t('flag', acc=(0,)),
    'collision_auto': t('arrows-minimize', acc=(0, 1)),
    'colored_components': t('color-swatch', acc=(0, 1)),
    'combine': t('layers-union', acc=(0,), fill=[0]),
    'compare': t('git-compare', acc=(-1, -2)),
    'compute': t('calculator', acc=(1, 2)),
    'configuration_table': t('table-options', acc=(-1, -2)),
    'constrainer': t('adjustments', acc=(1, 4, 7)),
    'contact_sets': t('chart-circles', acc=(0,)),
    'contact_new': tb('chart-circles', 'plus'),
    'contact_all': t('circles', acc=(0, 1, 2)),
    'contact_off': t('circle-off', acc=(-1,)),
    'copy': t('copy', acc=(0,)),
    'paste': t('clipboard', acc=(1,)),
    'delete': t('trash', acc=(0,)),
    'edit': t('pencil', acc=(0,)),
    'rename': t('cursor-text', acc=(0,)),
    'new': t('file-plus', acc=(-1, -2)),
    'open': t('folder-open', acc=(0,)),
    'import': t('file-import', acc=(-1,)),
    'export': t('file-export', acc=(-1,)),
    'folder': t('folder', fill=[0], fill_role='p1'),
    'list': t('list', acc=(0, 1, 2)),
    'filter': t('filter', acc=(0,)),
    'library': t('books', acc=(0,)),
    'material': t('texture', acc=(0, 1, 2)),
    'measure': t('ruler-measure', acc=(-1, -2, -3)),
    'inspect': t('zoom-scan', acc=(-1,)),
    'select': t('pointer', acc=(0,), fill=[0]),
    'move': t('arrows-move', acc=(0, 1, 2, 3)),
    'scale': t('arrows-diagonal', acc=(0, 1)),
    'snap': t('magnet', acc=(1, 2)),
    'star': t('star', acc=(0,), fill=[0]),
    'status_error': t('alert-circle', acc=(0, 1, 2), acc_role='o3'),
    'status_warning': t('alert-triangle', acc=(0, 1, 2), acc_role='y2'),
    'status_recovery': t('file-alert', acc=(-1, -2)),
    'update': t('refresh', acc=(0, 1)),
    'restore': t('restore', acc=(0, 1)),
    'rollback': t('history', acc=(0,)),
    'revert': t('arrow-back-up', acc=(0,)),
    'reorder': t('arrows-sort', acc=(0, 1)),
    'dots': t('dots'),
    'eraser': t('eraser', acc=(1,)),
    'explode': t('box-multiple', acc=(0,)),
    'finish': t('check', acc=(0,)),
    'finish_edit': t('circle-check', acc=(1,)),
    'placeholder': t('help-square'),
    'params': t('variable', acc=(1, 2)),
    'graph': t('hierarchy-2', acc=(0,)),
    'feature_group': t('folders', acc=(0,)),
    'timeline_1d': t('timeline', acc=(0,)),
    'timeline_2d': t('chart-dots-3', acc=(0, 1, 2, 3)),
    'timeline_play': t('player-play', acc=(0,), fill=[0]),
    'timeline_stop': t('player-stop', acc=(0,), fill=[0]),
    'play': t('player-play', acc=(0,), fill=[0]),
    'dxf': t('file-vector', acc=(-1, -2, -3)),
    'svg': t('vector-bezier', acc=(-1, -2)),
    'print_face': t('printer', acc=(0,)),
    'fastener': t('nut', acc=(1,)),
    'environment_map': t('world', acc=(1, 2)),
    'interference': t('layers-intersect', acc=(1,), fill={1: 'a1'}),
    'intersect': t('layers-intersect-2', acc=(0,), fill=[0]),
    'reach': t('target-arrow', acc=(-1, -2)),
    'decal': t('sticker', acc=(1,)),
    'drive': t('steering-wheel', acc=(1, 2, 3)),
    'flat': t('cube-unfolded', acc=(0,)),
    'mesh_body': t('vector-triangle', acc=(-1, -2, -3)),
    'trace': t('route', acc=(-1,)),
    'section': t('slice', acc=(0,)),
    'rest': t('arrow-bar-to-down', acc=(0, 1)),
    'motion_link': t('link-plus', acc=(-1, -2)),
    'rigid_group': t('lock', acc=(0,)),
    'gear': t('settings', acc=(0,)),
    'surface': t('wave-sine', acc=(0,)),
    'plastic_assign': t('droplet', acc=(0,), fill=[0]),
    'plastic_rule': t('list-check', acc=(0, 1, 2)),
    'sheet_rules': t('clipboard-list', acc=(-1, -2, -3)),
    # Render workspace: the camera, lights, looks and output.
    'render_all_shots': t('photo-video', acc=(0,)),
    'render_appearance': t('sphere', acc=(0,)),
    'render_aspect_frame': t('aspect-ratio', acc=(1, 2)),
    'render_backdrop': t('background', acc=(0, 1)),
    'render_cancel': t('photo-x', acc=(-1, -2)),
    'render_check': t('photo-check', acc=(-1,)),
    'render_compare': t('git-compare', acc=(-1, -2)),
    'render_copy_look': t('copy-check', acc=(-1,)),
    'render_environment': t('world', acc=(0,)),
    'render_execute': t('player-record', acc=(0,), fill=[0]),
    'render_export_image': t('photo-down', acc=(-1, -2)),
    'render_exposure': t('brightness', acc=(1,)),
    'render_fit_product': t('focus-centered', acc=(0,)),
    'render_frame_guides': t('layout-grid', acc=(0, 1, 2, 3)),
    'render_from_material': t('texture', acc=(0, 1, 2)),
    'render_ground': t('shadow', acc=(-1,)),
    'render_image': t('photo', acc=(1, 2)),
    'render_lens': t('aperture', acc=(1, 2, 3, 4, 5, 6)),
    'render_library': t('books', acc=(-1, -2)),
    'render_light_area': t('lamp', acc=(0,)),
    'render_light_by_highlight': t('sun-high', acc=(0,)),
    'render_light_point': t('bulb', acc=(1,)),
    'render_light_spot': t('lamp-2', acc=(0,)),
    'render_lighting_presets': t('bulb', acc=(0,)),
    'render_output_size': t('dimensions', acc=(0, 1, 2, 3)),
    'render_paint': t('paint', acc=(0,)),
    'render_pick_up': t('color-picker', acc=(0,)),
    'render_quality': t('adjustments', acc=(1, 4, 7)),
    'render_replace_all': t('replace', acc=(-1, -2)),
    'render_results': t('photo-search', acc=(-1, -2)),
    'render_same_look': t('color-filter', acc=(0, 1)),
    'render_scene': t('photo-scan', acc=(0,)),
    'render_shot': t('camera', acc=(1,)),
    'render_shots_strip': t('movie', acc=(1, 2, 3, 4)),
    'render_solo_light': t('bulb', acc=(1, 2, 3)),
    'render_sun': t('sun', acc=(0,)),
    'render_transparent_background': t('background', acc=(2, 3)),
    'render_update_shot': t('camera-cog', acc=(-1,)),
})

# ---- SolidCraft v0.69.1: stand-ins until each id gets its own recipe --------------------------
# One plain Tabler glyph for every id upstream added since v0.55.0, so the tree builds. Give an id
# a recipe above (or a drawing in originals.py) and drop it here; the list must be empty at release.
STAND_INS_FLAT = (
    'drag_assembly', 'drag_joint', 'drag_none', 'drag_subassembly', 'line_width_ideal',
    'line_width_paper', 'review_mark', 'weld_contour_butt_blended', 'weld_contour_butt_concave',
    'weld_contour_butt_convex', 'weld_contour_butt_flat', 'weld_contour_butt_none',
    'weld_contour_edge_convex', 'weld_contour_edge_flat', 'weld_contour_edge_none',
    'weld_contour_fillet_blended', 'weld_contour_fillet_concave', 'weld_contour_fillet_convex',
    'weld_contour_fillet_flat', 'weld_contour_fillet_none', 'weld_contour_plug_concave',
    'weld_contour_plug_convex', 'weld_contour_plug_flat', 'weld_contour_plug_none',
    'weld_face_standard', 'weld_side_arrow', 'weld_side_both', 'weld_side_other',
    'weld_symbol_bevel', 'weld_symbol_edge', 'weld_symbol_fillet', 'weld_symbol_flare_bevel',
    'weld_symbol_flare_v', 'weld_symbol_hy', 'weld_symbol_j', 'weld_symbol_jj', 'weld_symbol_k',
    'weld_symbol_plug', 'weld_symbol_seam', 'weld_symbol_spot', 'weld_symbol_square',
    'weld_symbol_stud', 'weld_symbol_surfacing', 'weld_symbol_tack', 'weld_symbol_u',
    'weld_symbol_uu', 'weld_symbol_v', 'weld_symbol_x', 'weld_symbol_y',
)
STAND_INS_MODEL = (
    'drag_scope_assembly', 'drag_scope_joint', 'drag_scope_none', 'drag_scope_subassembly',
    'drawing_centre_line', 'end_plate', 'extend_law', 'face_offset_curve', 'favorite_look',
    'helix', 'jog', 'joint_folder', 'living_hinge', 'midsurface', 'overhang_analysis',
    'tspline', 'tspline_merge', 'tspline_split', 'wedge',
)
FLAT.update({i: t('square-rounded') for i in STAND_INS_FLAT if i not in FLAT})
MODEL.update({i: t('square-rounded') for i in STAND_INS_MODEL if i not in MODEL})

# ---------------------------------------------------------------------------------------------

def _ids(fam):
    d = os.path.join(UPSTREAM, fam)
    return sorted(f[:-4] for f in os.listdir(d) if f.endswith('.svg'))


def _resolve():
    out = {'model': dict(MODEL), 'flat': dict(FLAT), 'workspace': dict(WORKSPACE), 'small': dict(SMALL)}
    for fam, ids in UPSTREAM_MIT.items():
        for iid in ids:
            out[fam][iid] = U()
    for fam in ('model', 'flat', 'workspace'):
        for iid in _ids(fam):
            if iid in out[fam]:
                continue
            for name in (iid + '_', iid):
                fn = getattr(originals, name, None)
                if callable(fn) and not [p for p in inspect.signature(fn).parameters.values() if p.default is p.empty]:
                    out[fam][iid] = fn
                    break
    return out


RECIPES = None


def _finish():
    global RECIPES
    RECIPES = _resolve()
