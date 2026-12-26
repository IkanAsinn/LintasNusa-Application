extends Control
## The road to the start: a line that fills up, and a small car at its end.

const Kit := preload("res://scripts/ui_kit.gd")
## Outline, windows, where the wheels are and how large: seen from the left,
## driving to the right, in pixels from the road.
const SHAPES := {
	"suv": [
		[Vector2(-34, -7), Vector2(-33, -19), Vector2(-28, -31), Vector2(6, -31), Vector2(15, -20),
			Vector2(31, -17), Vector2(34, -13), Vector2(34, -6), Vector2(-34, -6)],
		[[Vector2(-26, -28), Vector2(-14, -28), Vector2(-14, -20), Vector2(-29, -20)],
			[Vector2(-11, -28), Vector2(4, -28), Vector2(11, -20), Vector2(-11, -20)]],
		[-20.0, 20.0], 8.0],
	"jeep": [
		[Vector2(-30, -9), Vector2(-30, -35), Vector2(5, -35), Vector2(10, -23), Vector2(31, -22),
			Vector2(31, -14), Vector2(35, -14), Vector2(35, -9)],
		[[Vector2(-27, -32), Vector2(-13, -32), Vector2(-13, -23), Vector2(-27, -23)],
			[Vector2(-10, -32), Vector2(3, -32), Vector2(7, -23), Vector2(-10, -23)]],
		[-19.0, 21.0], 9.5],
	"coupe": [
		[Vector2(-34, -6), Vector2(-35, -16), Vector2(-28, -19), Vector2(-13, -26), Vector2(1, -26),
			Vector2(13, -18), Vector2(31, -13), Vector2(35, -9), Vector2(35, -5), Vector2(-34, -5)],
		[[Vector2(-12, -24), Vector2(0, -24), Vector2(9, -18), Vector2(-22, -18)]],
		[-21.0, 21.0], 7.5],
	"van": [
		[Vector2(-38, -7), Vector2(-38, -36), Vector2(-33, -39), Vector2(14, -39), Vector2(28, -24),
			Vector2(38, -19), Vector2(39, -7)],
		[[Vector2(-34, -34), Vector2(-21, -34), Vector2(-21, -23), Vector2(-34, -23)],
			[Vector2(-18, -34), Vector2(-5, -34), Vector2(-5, -23), Vector2(-18, -23)],
			[Vector2(-2, -34), Vector2(13, -34), Vector2(23, -23), Vector2(-2, -23)]],
		[-23.0, 25.0], 7.5],
	"truck": [
		[Vector2(-43, -9), Vector2(-43, -41), Vector2(16, -41), Vector2(16, -45), Vector2(19, -45),
			Vector2(19, -15), Vector2(21, -15), Vector2(21, -36), Vector2(36, -36), Vector2(41, -20),
			Vector2(42, -7), Vector2(20, -7), Vector2(20, -9)],
		[[Vector2(-41, -36), Vector2(16, -36), Vector2(16, -34), Vector2(-41, -34)],
			[Vector2(-41, -31), Vector2(16, -31), Vector2(16, -29), Vector2(-41, -29)],
			[Vector2(24, -33), Vector2(34, -33), Vector2(38, -22), Vector2(24, -22)]],
		[-20.0, 27.0], 7.5],
	"bus": [
		[Vector2(-72, -7), Vector2(-72, -44), Vector2(-68, -48), Vector2(66, -48), Vector2(71, -40),
			Vector2(73, -7)],
		[[Vector2(-67, -42), Vector2(-42, -42), Vector2(-42, -25), Vector2(-67, -25)],
			[Vector2(-39, -42), Vector2(-14, -42), Vector2(-14, -25), Vector2(-39, -25)],
			[Vector2(-11, -42), Vector2(14, -42), Vector2(14, -25), Vector2(-11, -25)],
			[Vector2(17, -42), Vector2(42, -42), Vector2(42, -25), Vector2(17, -25)],
			[Vector2(47, -42), Vector2(67, -42), Vector2(71, -20), Vector2(47, -20)]],
		[-40.0, 45.0], 8.5],
	# The rider and the fork are drawn as lines, see _draw_rider.
	"bike": [
		[Vector2(-22, -30), Vector2(-8, -25), Vector2(-2, -29), Vector2(8, -29), Vector2(11, -33),
			Vector2(17, -26), Vector2(12, -18), Vector2(6, -8), Vector2(-7, -8), Vector2(-9, -19)],
		[],
		[-16.0, 18.0], 8.0],
}
const KINDS := {
	"yamaneko_trail": "jeep", "ryusei_gt": "coupe", "akatsuki_rs": "coupe", "hakobi": "van",
	"goriki_6": "truck", "goriki_16": "truck",
	"daitetsu_26": "truck",
	"tenryu_liner": "bus", "suzume_125": "bike", "raiko_250rr": "bike", "ryujin_1000rr": "bike"}

## Which vehicle drives along the line.
var vehicle := ""
## From 0 to 1; the car follows smoothly.
var share := 0.0
var _shown := 0.0
var _bold := Kit.bold()


func _process(delta: float) -> void:
	_shown = lerpf(_shown, share, 1.0 - exp(-5.0 * delta))
	if share >= 1.0 and _shown > 0.998:
		_shown = 1.0
	queue_redraw()


func _draw() -> void:
	var road := size.y - 30.0
	var from := 34.0
	var to := size.x - 130.0
	var x := lerpf(from, to, _shown)
	# Asphalt with a dashed line, painted gold as far as the car has come.
	draw_rect(Rect2(0.0, road, size.x - 96.0, 12.0), Color(0.05, 0.07, 0.11, 0.9))
	var dash := 10.0
	while dash < size.x - 110.0:
		draw_rect(Rect2(dash, road + 5.0, 18.0, 2.0), Color(1, 1, 1, 0.35))
		dash += 34.0
	draw_polygon(
		PackedVector2Array([Vector2(0, road), Vector2(x, road), Vector2(x, road + 12.0), Vector2(0, road + 12.0)]),
		PackedColorArray([Kit.RED, Kit.GOLD, Kit.GOLD, Kit.RED]))
	var bounce := sin(Time.get_ticks_msec() * 0.018) * 0.7 if _shown < 1.0 else 0.0
	_draw_car(Vector2(x, road + bounce))
	draw_string(_bold, Vector2(size.x - 84.0, road + 15.0), "%d%%" % roundi(_shown * 100.0),
		HORIZONTAL_ALIGNMENT_RIGHT, 84.0, 30, Kit.CREAM)


func _draw_car(at: Vector2) -> void:
	var shape: Array = SHAPES[KINDS.get(vehicle, "suv")]
	var outline := PackedVector2Array(shape[0])
	var front := 0.0
	var back := 0.0
	for point in outline:
		front = maxf(front, point.x)
		back = minf(back, point.x)
	var lamp := at + Vector2(front - 1.0, -13.0 if front > 25.0 else -26.0)
	draw_polygon(
		PackedVector2Array([lamp, lamp + Vector2(70, -8), lamp + Vector2(70, 14)]),
		PackedColorArray([Color(1, 0.93, 0.7, 0.55), Color(1, 0.93, 0.7, 0), Color(1, 0.93, 0.7, 0)]))
	var move := Transform2D(0.0, at)
	draw_colored_polygon(move * outline, Kit.CREAM)
	for pane: Array in shape[1]:
		draw_colored_polygon(move * PackedVector2Array(pane), Kit.INK)
	if shape == SHAPES["bike"]:
		_draw_rider(at)
	draw_rect(Rect2(at + Vector2(back, -13.0 if front > 25.0 else -29.0), Vector2(3, 4)), Kit.RED)
	var turn := at.x / 7.0
	for wheel: float in shape[2]:
		var hub := at + Vector2(wheel, 2.0 - shape[3])
		draw_circle(hub, shape[3], Color(0.04, 0.05, 0.07), true, -1.0, true)
		draw_circle(hub, 4.2, Kit.GOLD, true, -1.0, true)
		var spoke := Vector2.from_angle(turn) * 4.0
		draw_line(hub - spoke, hub + spoke, Kit.INK, 1.5, true)


func _draw_rider(at: Vector2) -> void:
	for limb: Array in [
		[Vector2(12, -28), Vector2(18, -8), 3.0], [Vector2(-9, -12), Vector2(-16, -7), 3.0],
		[Vector2(-7, -30), Vector2(2, -43), 8.0], [Vector2(2, -42), Vector2(6, -34), 3.5],
		[Vector2(6, -34), Vector2(13, -33), 3.5]]:
		draw_line(at + limb[0], at + limb[1], Kit.CREAM, limb[2], true)
	# The leg shows against the machine.
	draw_polyline(PackedVector2Array([at + Vector2(-7, -28), at + Vector2(4, -23), at + Vector2(-3, -11)]), Kit.INK, 3.0, true)
	draw_circle(at + Vector2(6, -49), 5.5, Kit.GOLD, true, -1.0, true)
	draw_line(at + Vector2(8, -49), at + Vector2(11.5, -48), Kit.INK, 3.0, true)
