"""Models and renders the 3D interface icons. Every icon shares one camera, light rig and set of materials.

    blender --background --factory-startup --python assets/icons/render.py -- [options] [icon ...]

Options: --sizes 256 512, --samples 96, --out <folder> (default: this folder). Renders all
icons unless some are named. The pictures go to a folder per size, such as 512/pen.png.
Icons are modeled facing the front (x right, z up) and scaled to fill the frame equally.
"""

import argparse
import math
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

ELEVATION = math.radians(25)
TURN = math.radians(-22)  # the camera stands a little to the left
FILL = 0.88  # share of the frame that the longest side of an icon takes

VIOLET, BLUE, CORAL, WHITE = "7b5cff", "2f8bff", "ff5a4d", "f3f1fb"
YELLOW, GREEN, CYAN, INK = "ffd21f", "34d17a", "2fe0ff", "2a2740"


# --- materials ------------------------------------------------------------------------------------


def linear(color):
    channels = [int(color[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    return [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels] + [1.0]


def material(name, **inputs):
    if found := bpy.data.materials.get(name):
        return found
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    shader = next(n for n in made.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    for key, value in inputs.items():
        shader.inputs[key.replace("_", " ")].default_value = value
    return made


def clay(color):
    return material(
        f"clay {color}",
        Base_Color=linear(color),
        Roughness=0.42,
        Coat_Weight=0.35,
        Coat_Roughness=0.22,
        Subsurface_Weight=0.12,
        Subsurface_Scale=0.15,
    )


def glass(color):
    return material(
        f"glass {color}",
        Base_Color=linear(color),
        Roughness=0.32,
        IOR=1.35,
        Transmission_Weight=0.72,
        Coat_Weight=0.6,
        Coat_Roughness=0.12,
        Emission_Color=linear(color),
        Emission_Strength=0.12,
    )


def pane(color):
    """Thin frosted glass that lets the app behind the icon show through."""
    return material(
        f"pane {color}",
        Base_Color=linear(color),
        Roughness=0.35,
        Coat_Weight=0.8,
        Coat_Roughness=0.1,
        Emission_Color=linear(color),
        Emission_Strength=0.15,
        Alpha=0.42,
    )


def metal(color):
    return material(f"metal {color}", Base_Color=linear(color), Metallic=1.0, Roughness=0.28)


def glow(color, strength=2.2):
    return material(
        f"glow {color} {strength}",
        Base_Color=linear(color),
        Roughness=0.3,
        Emission_Color=linear(color),
        Emission_Strength=strength,
    )


def halo(color):
    """Light in the air: strongest in the middle of a ball and nothing at its edge."""
    made = bpy.data.materials.get(f"halo {color}")
    if made:
        return made
    made = bpy.data.materials.new(f"halo {color}")
    made.use_nodes = True
    tree = made.node_tree
    tree.nodes.clear()
    out, mix = tree.nodes.new("ShaderNodeOutputMaterial"), tree.nodes.new("ShaderNodeMixShader")
    clear, light = tree.nodes.new("ShaderNodeBsdfTransparent"), tree.nodes.new("ShaderNodeEmission")
    facing, power = tree.nodes.new("ShaderNodeLayerWeight"), tree.nodes.new("ShaderNodeMath")
    facing.inputs["Blend"].default_value = 0.5
    invert = tree.nodes.new("ShaderNodeMath")
    invert.operation, power.operation = "SUBTRACT", "POWER"
    invert.inputs[0].default_value = 1.0
    power.inputs[1].default_value = 2.6
    light.inputs["Color"].default_value = linear(color)
    light.inputs["Strength"].default_value = 1.6
    tree.links.new(facing.outputs["Facing"], invert.inputs[1])
    tree.links.new(invert.outputs[0], power.inputs[0])
    tree.links.new(power.outputs[0], mix.inputs[0])
    tree.links.new(clear.outputs[0], mix.inputs[1])
    tree.links.new(light.outputs[0], mix.inputs[2])
    tree.links.new(mix.outputs[0], out.inputs[0])
    return made


# --- modeling -------------------------------------------------------------------------------------


def add(data, look, at=(0, 0, 0), turn=(0, 0, 0), smooth=True):
    thing = bpy.data.objects.new("part", data)
    bpy.context.scene.collection.objects.link(thing)
    thing.location = at
    thing.rotation_euler = [math.radians(a) for a in turn]
    data.materials.append(look)
    if smooth and isinstance(data, bpy.types.Mesh):
        data.polygons.foreach_set("use_smooth", [True] * len(data.polygons))
    return thing


def bevel(thing, width, segments=6):
    modifier = thing.modifiers.new("bevel", "BEVEL")
    modifier.width, modifier.segments, modifier.limit_method = width, segments, "ANGLE"
    modifier.angle_limit = math.radians(25)
    modifier.harden_normals = True
    return thing


def solid(points, faces, look, round_by=0.0, **place):
    mesh = bpy.data.meshes.new("solid")
    mesh.from_pydata(points, [], faces)
    mesh.update()
    thing = add(mesh, look, **place)
    return bevel(thing, round_by) if round_by else thing


def block(size, look, round_by, taper=1.0, **place):
    """A box; `taper` is how wide its bottom is compared with its top."""
    x, y, z = (s / 2 for s in size)
    points = [(sx * x * k, sy * y * k, sz) for sz, k in ((-z, taper), (z, 1)) for sx, sy in SQUARE]
    return solid(points, BOX_FACES, look, round_by, **place)


SQUARE = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
BOX_FACES = [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]


def lathe(profile, look, round_by=0.03, sides=96, **place):
    """Turn a list of (radius, height), from bottom to top, around the z axis."""
    points, faces = [], []
    for radius, z in profile:
        for i in range(sides):
            a = math.tau * i / sides
            points.append((max(radius, 1e-3) * math.cos(a), max(radius, 1e-3) * math.sin(a), z))
    for ring in range(len(profile) - 1):
        for i in range(sides):
            j = (i + 1) % sides
            a, b = ring * sides, (ring + 1) * sides
            faces.append((a + i, a + j, b + j, b + i))
    faces.append(tuple(reversed(range(sides))))
    faces.append(tuple(range((len(profile) - 1) * sides, len(profile) * sides)))
    return solid(points, faces, look, round_by, **place)


def ball(radius, look, **place):
    profile = [(radius * math.sin(math.pi * i / 48), -radius * math.cos(math.pi * i / 48)) for i in range(49)]
    return lathe(profile, look, 0, **place)


def tube(points, radius, look, closed=False, **place):
    """A round line through points on the front plane, with round ends."""
    curve = bpy.data.curves.new("tube", "CURVE")
    curve.dimensions, curve.bevel_depth, curve.bevel_resolution = "3D", radius, 10
    line = curve.splines.new("POLY")
    line.points.add(len(points) - 1)
    line.use_cyclic_u = closed
    for point, (x, z) in zip(line.points, points, strict=True):
        point.co = (x, 0, z, 1)
    line.use_smooth = True
    thing = add(curve, look, **place)
    if not closed:
        for x, z in (points[0], points[-1]):
            ball(radius, look, at=Vector(place.get("at", (0, 0, 0))) + Vector((x, 0, z)))
    return thing


def plate(outline, depth, look, round_by, **place):
    """A flat shape on the front plane, given thickness."""
    n = len(outline)
    points = [(x, y, z) for y in (-depth / 2, depth / 2) for x, z in outline]
    faces = [tuple(range(n)), tuple(reversed(range(n, 2 * n)))]
    faces += [(i + n, (i + 1) % n + n, (i + 1) % n, i) for i in range(n)]
    return solid(points, faces, look, round_by, **place)


def arc(radius, start, end, steps=64):
    angles = [math.radians(start + (end - start) * i / steps) for i in range(steps + 1)]
    return [(radius * math.cos(a), radius * math.sin(a)) for a in angles]


def rounded(width, height, radius):
    corners = [(1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)]
    outline = []
    for sx, sz, start in corners:
        cx, cz = sx * (width / 2 - radius), sz * (height / 2 - radius)
        outline += [(cx + x, cz + z) for x, z in arc(radius, start, start + 90, 12)]
    return outline


def pointer(at, angle, size, look):
    """The head of an arrow: a plump rounded triangle. `angle` is where it points, 0 is right."""
    outline = [(size, 0), (-size * 0.62, size * 0.92), (-size * 0.62, -size * 0.92)]
    a = math.radians(angle)
    turned = [(x * math.cos(a) - z * math.sin(a), x * math.sin(a) + z * math.cos(a)) for x, z in outline]
    return plate(turned, size * 0.75, look, size * 0.2, at=(at[0], 0, at[1]))


def text(body, size, depth, look, at):
    curve = bpy.data.curves.new("text", "FONT")
    curve.body, curve.size, curve.align_x, curve.align_y = body, size, "CENTER", "CENTER"
    font = Path("C:/Windows/Fonts/ariblk.ttf")
    if font.exists():
        curve.font = bpy.data.fonts.load(str(font), check_existing=True)
    curve.extrude, curve.bevel_depth, curve.bevel_resolution = depth / 2, 0.045, 6
    return add(curve, look, at=at, turn=(90, 0, 0))


def tilt(angle):
    """Turn everything made so far around the axis that points at the viewer."""
    spin = Matrix.Rotation(math.radians(angle), 4, "Y")
    for thing in parts():
        thing.matrix_world = spin @ thing.matrix_basis


def parts():
    return [o for o in bpy.context.scene.objects if o.name.startswith("part")]


# --- the icons ------------------------------------------------------------------------------------


def pen():
    lathe([(0.30, 0.0), (0.36, 0.1), (0.36, 1.35), (0.30, 1.5)], clay(VIOLET), 0.05)
    lathe([(0.375, -0.02), (0.375, 0.12)], metal("ffcf70"), 0.03)
    lathe([(0.23, -0.42), (0.30, -0.02)], clay(INK), 0.03)
    # The nib: a leaf of metal with a slit and a hole.
    nib = [
        (0, -1.12),
        (0.12, -0.86),
        (0.235, -0.56),
        (0.17, -0.34),
        (-0.17, -0.34),
        (-0.235, -0.56),
        (-0.12, -0.86),
    ]
    plate(nib, 0.2, metal("ffcf70"), 0.05, at=(0, -0.05, 0))
    tube([(0, -1.0), (0, -0.66)], 0.016, clay(INK), at=(0, -0.155, 0))
    ball(0.05, clay(INK), at=(0, -0.14, -0.62))
    tilt(42)


def highlighter():
    block((0.86, 0.62, 1.25), clay(WHITE), 0.16, at=(0, 0, 0.72))
    block((0.88, 0.64, 0.3), clay(GREEN), 0.1, at=(0, 0, 0.98))
    block((0.80, 0.56, 0.42), glass(GREEN), 0.09, taper=0.66, at=(0, 0, -0.08))
    # A chisel tip, cut at an angle.
    x, y = 0.21, 0.13
    low = [(sx * x, sy * y, -0.62 + (0.13 if sx > 0 else -0.13)) for sx, sy in SQUARE]
    top = [(sx * x * 1.1, sy * y * 1.1, -0.2) for sx, sy in SQUARE]
    solid(low + top, BOX_FACES, glow("d8ff3a", 1.1), 0.045)
    ball(0.40, halo("d8ff3a"), at=(0, 0, -0.52))
    tilt(38)


def shapes():
    block((0.95, 0.95, 0.95), clay(BLUE), 0.13, at=(0.42, 0.25, -0.38), turn=(0, 0, 18))
    ball(0.60, glass(VIOLET), at=(-0.48, -0.30, -0.42))
    tube([(-0.42, 0.28), (0.36, 0.86)], 0.15, clay(CORAL), at=(0, -0.15, 0.05))
    pointer((0.52, 1.03), 37, 0.40, clay(CORAL)).location.y = -0.15


def text_icon():
    text("Aa", 1.7, 0.42, clay(WHITE), (-0.12, 0, 0.1))
    low, high = -0.72, 0.86
    tube([(1.12, low), (1.12, high)], 0.095, glow(VIOLET, 0.7))
    for z in (low, high):
        tube([(0.94, z), (1.30, z)], 0.095, glow(VIOLET, 0.7))


def eraser():
    block((0.95, 0.62, 0.62), clay("ff8f9c"), 0.13, at=(0, 0, -0.62))
    block((1.0, 0.67, 1.1), clay(VIOLET), 0.09, at=(0, 0, 0.12))
    block((1.015, 0.685, 0.2), clay(WHITE), 0.03, at=(0, 0, 0.02))
    tilt(40)


def laser_pointer():
    lathe([(0.17, -0.55), (0.22, -0.4), (0.22, 1.1), (0.17, 1.22)], clay(INK), 0.04)
    lathe([(0.232, 0.62), (0.232, 0.74)], glow(CYAN, 1.8), 0.02)
    lathe([(0.232, -0.36), (0.232, -0.26)], glow(CYAN, 1.8), 0.02)
    block((0.14, 0.1, 0.3), clay(CORAL), 0.04, at=(0, -0.21, 0.24))
    ball(0.15, glow("ff2d3d", 3.0), at=(0, 0, -0.62))
    ball(0.46, halo("ff2d3d"), at=(0, 0, -0.64))
    tilt(42)


def arrow():
    tube([(-0.78, -0.78), (0.30, 0.30)], 0.19, clay(CORAL))
    pointer((0.46, 0.46), 45, 0.56, clay(CORAL))


def line():
    tube([(-0.74, -0.74), (0.74, 0.74)], 0.13, clay(WHITE))
    for end in (-0.74, 0.74):
        ball(0.27, clay(VIOLET), at=(end, 0, end))


def rectangle():
    tube(rounded(1.9, 1.4, 0.26), 0.15, clay(BLUE), closed=True)
    plate(rounded(1.8, 1.3, 0.22), 0.08, pane(BLUE), 0.02)


def circle():
    tube(arc(0.86, 0, 360, 96)[:-1], 0.16, clay(VIOLET), closed=True)
    plate(arc(0.8, 0, 360, 96)[:-1], 0.08, pane(VIOLET), 0.02)


def blur_redact():
    looks = [glass(WHITE), glass(VIOLET), clay(VIOLET), glass(BLUE), clay(WHITE), clay(BLUE)]
    pattern = [[0, 2, 1, 4], [3, 4, 5, 1], [2, 1, 0, 3], [5, 0, 3, 2]]
    for row, line in enumerate(pattern):
        for column, look in enumerate(line):
            depth = 0.34 + 0.16 * ((row * 7 + column * 3) % 3)
            at = ((column - 1.5) * 0.47, -depth / 2, (1.5 - row) * 0.47)
            block((0.43, depth, 0.43), looks[look], 0.07, at=at)


def color_wheel():
    colors = [CORAL, "ff9f2e", YELLOW, GREEN, BLUE, VIOLET]
    for i, color in enumerate(colors):
        start, end = 90 - i * 60 - 2.5, 90 - (i + 1) * 60 + 2.5
        plate(arc(0.98, end, start, 20) + arc(0.46, start, end, 20), 0.36, clay(color), 0.06)
    ball(0.33, clay(WHITE))


def stroke(radius, look):
    line = [(-0.95 + 1.9 * t, 0.42 * math.sin(t * math.tau)) for t in (i / 60 for i in range(61))]
    tube(line, radius, look)


def undo():
    tube(arc(0.62, -150, 100), 0.17, clay(WHITE), at=(0.12, 0, -0.12))
    pointer((-0.24, 0.49), 188, 0.46, clay(VIOLET))


def clear_canvas():
    lathe([(0.52, -0.85), (0.68, 0.42)], pane(CORAL), 0.09)
    lathe([(0.80, 0.52), (0.80, 0.70)], clay(CORAL), 0.07)
    tube(arc(0.24, 0, 180, 24), 0.07, clay(CORAL), at=(0, 0, 0.70))
    for x in (-0.24, 0.02, 0.28):
        tube([(x * 0.86, -0.55), (x, 0.18)], 0.045, clay(WHITE), at=(0, -0.62, 0))


def pin_lock():
    lathe([(0.012, -1.15), (0.055, -0.95), (0.055, -0.1)], metal("d9dcec"), 0.0)
    lathe(
        [(0.56, -0.16), (0.56, 0.0), (0.27, 0.12), (0.22, 0.52), (0.40, 0.64), (0.40, 0.82)],
        clay(CORAL),
        0.05,
    )
    tilt(32)


ICONS = {
    "pen": pen,
    "highlighter": highlighter,
    "shapes": shapes,
    "text": text_icon,
    "eraser": eraser,
    "laser_pointer": laser_pointer,
    "arrow": arrow,
    "line": line,
    "rectangle": rectangle,
    "circle": circle,
    "blur_redact": blur_redact,
    "color_wheel": color_wheel,
    "stroke_thin": lambda: stroke(0.075, clay(WHITE)),
    "stroke_thick": lambda: stroke(0.24, clay(WHITE)),
    "undo": undo,
    "clear_canvas": clear_canvas,
    "pin_lock": pin_lock,
}


# --- the studio -----------------------------------------------------------------------------------


def studio(samples):
    """An empty scene with the camera and lights that all icons share. Returns the camera's axes."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    view = Vector(
        (math.sin(TURN) * math.cos(ELEVATION), -math.cos(TURN) * math.cos(ELEVATION), math.sin(ELEVATION))
    )
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type, camera.data.ortho_scale = "ORTHO", 2.0
    camera.location = view * 10
    camera.rotation_euler = view.to_track_quat("Z", "Y").to_euler()
    scene.collection.objects.link(camera)
    scene.camera = camera

    axes = camera.rotation_euler.to_matrix()
    lights = [  # where it is seen from the camera (right, up, towards us), size, power, color
        ((-2.6, 3.2, 3.6), 3.2, 300, (1.0, 0.97, 0.93)),
        ((3.4, 0.4, 3.0), 4.0, 70, (0.86, 0.90, 1.0)),
        ((3.0, 2.2, -3.0), 1.6, 330, (0.72, 0.66, 1.0)),
        ((-3.2, -0.6, -2.6), 1.6, 220, (0.55, 0.82, 1.0)),
    ]
    for at, width, power, color in lights:
        lamp = bpy.data.lights.new("light", "AREA")
        lamp.shape, lamp.size, lamp.energy, lamp.color = "DISK", width, power, color
        thing = bpy.data.objects.new("light", lamp)
        thing.location = axes @ Vector(at)
        thing.rotation_euler = thing.location.to_track_quat("Z", "Y").to_euler()
        scene.collection.objects.link(thing)
    scene.world = bpy.data.worlds.new("world")
    scene.world.use_nodes = True
    sky = next(n for n in scene.world.node_tree.nodes if n.type == "BACKGROUND")
    sky.inputs["Color"].default_value = (0.78, 0.80, 1.0, 1.0)
    sky.inputs["Strength"].default_value = 0.42

    scene.render.engine = "CYCLES"
    scene.cycles.samples, scene.cycles.use_denoising = samples, True
    scene.cycles.film_transparent_glass = True
    scene.cycles.seed = 1
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "Khronos PBR Neutral"
    return axes


def frame(axes):
    """Move and scale the icon so that it fills the picture and sits in its middle."""
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    seen = []
    for thing in parts():
        made = thing.evaluated_get(graph)
        mesh = made.to_mesh()
        seen += [axes.transposed() @ (thing.matrix_world @ v.co) for v in mesh.vertices]
        made.to_mesh_clear()
    low = Vector(min(p[i] for p in seen) for i in range(3))
    high = Vector(max(p[i] for p in seen) for i in range(3))
    scale = 2.0 * FILL / max(high.x - low.x, high.y - low.y)
    fit = Matrix.Scale(scale, 4) @ Matrix.Translation(-(axes @ ((low + high) / 2)))
    icon = [o for o in bpy.context.scene.objects if o.type in {"MESH", "CURVE", "FONT"}]
    for thing in icon:
        thing.matrix_world = fit @ thing.matrix_world


def main():
    options = argparse.ArgumentParser()
    options.add_argument("names", nargs="*", default=[])
    options.add_argument("--sizes", type=int, nargs="+", default=[256, 512])
    options.add_argument("--samples", type=int, default=96)
    options.add_argument("--out", type=Path, default=Path(__file__).parent)
    arguments = options.parse_args(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
    for name in arguments.names or ICONS:
        axes = studio(arguments.samples)
        ICONS[name]()
        frame(axes)
        render = bpy.context.scene.render
        for size in arguments.sizes:
            render.resolution_x = render.resolution_y = size
            render.filepath = str((arguments.out / str(size) / f"{name}.png").resolve())
            bpy.ops.render.render(write_still=True)
        print("rendered", name, flush=True)


main()
