extends Node
## The camera of the promo video. Loads and drives on without drawing, then
## shows --clip pictures of the film, each made of --sub frames of the game.
## Started by record.py, which copies it into the project for that time.

## Frames before a clip: what depends on the last picture has to settle.
const LEAD := 8
## Physics steps per second, as in the project.
const TICKS := 120

@onready var world: DriveWorld = $Drive/World
var sub := 1
var lens: Camera3D
var car: Node3D
var heading := Vector3.FORWARD
var home := Vector3.ZERO
## How much of the clip is over, from 0 to 1.
var share := 0.0
var aim := Vector3.INF
var time := 0.0


func arg(key: String, other := "") -> String:
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--" + key + "="):
			return a.trim_prefix("--" + key + "=")
	return other


func numbers(key: String) -> PackedFloat64Array:
	return arg(key).split_floats(":")


func _ready() -> void:
	process_priority = 1000
	set_process(false)
	sub = maxi(int(arg("sub", "1")), 1)
	var view := get_viewport()
	var sun: DirectionalLight3D = $Drive/Sun
	var shadow := sun.shadow_enabled
	view.disable_3d = true
	while not world.has_begun():
		await get_tree().process_frame
	# Drives on without a picture. The game still needs a camera.
	var usual := view.get_camera_3d()
	var blind := Camera3D.new()
	blind.cull_mask = 0
	blind.far = 1.0
	add_child(blind)
	blind.make_current()
	sun.shadow_enabled = false
	view.disable_3d = true
	hurry(sub)
	for i in int(float(arg("warm", "0")) * 24.0):
		await get_tree().process_frame
	hurry(1)
	view.disable_3d = false
	sun.shadow_enabled = shadow
	usual.make_current()
	blind.queue_free()
	if arg("cam") + arg("rig") + arg("rise") + arg("top") != "":
		for key in arg("subject", "Bike,Car").split(","):
			if car == null:
				car = world.find_child(key, true, false)
		heading = -car.global_basis.z
		home = car.global_position
		lens = Camera3D.new()
		lens.far = usual.far
		lens.near = 0.2
		add_child(lens)
		lens.make_current()
		set_process(true)
	if arg("shade") != "":
		sun.directional_shadow_max_distance = float(arg("shade"))
	if arg("soft") != "":
		# Shadows cost most of the time without a graphics card.
		sun.directional_shadow_mode = DirectionalLight3D.SHADOW_ORTHOGONAL
		RenderingServer.directional_shadow_atlas_set_size(1024, true)
	for i in LEAD:
		await get_tree().process_frame
	if arg("lift") != "":
		var e: Environment = ($Drive/Environment as WorldEnvironment).environment
		e.tonemap_exposure *= float(arg("lift"))
	var first := Engine.get_process_frames()
	var places: PackedStringArray = []
	var count := int(arg("clip", "24"))
	# --every=N draws only every Nth picture, to look at a shot quickly.
	var every := int(arg("every", "1"))
	for i in count:
		var drawn := i % every == 0
		var parts := sub if drawn else 1
		view.disable_3d = not drawn
		hurry(1 if drawn else sub)
		var v := world.hud()
		var seen := [i, v.latitude, v.longitude, v.altitude, v.speed_kmh, Engine.get_process_frames()]
		places.append("%d,%.7f,%.7f,%.1f,%.1f,%d" % seen)
		for j in parts:
			share = (i + float(j) / parts) / maxf(count - 1, 1)
			await get_tree().process_frame
	print("CLIP frames %d to %d" % [first, Engine.get_process_frames()])
	print("\n".join(places))
	get_tree().quit()


## Lets `times` as much happen in a frame, in steps as long as ever.
func hurry(times: int) -> void:
	Engine.time_scale = times
	Engine.physics_ticks_per_second = TICKS * times


func _process(delta: float) -> void:
	time += delta
	if arg("rig") != "":
		# On the car: x right, y up, z back, then where it looks, then field of view.
		var r := numbers("rig")
		var shake := Vector3(sin(time * 31.0), sin(time * 43.0 + 1.0), 0.0) * 0.004
		lens.fov = r[6]
		lens.near = 0.03
		var from := Vector3(r[0], r[1], r[2]) + shake
		var to := Vector3(r[3], r[4], r[5]) + shake * 0.5
		var own := Transform3D(Basis.IDENTITY, from).looking_at(to, Vector3.UP)
		lens.global_transform = car.global_transform * own
	elif arg("rise") != "":
		# A drone that only climbs. From where the car begins: metres east and
		# north, height at both ends, then how it looks, which never changes:
		# degrees from north to the east, and down. Then field of view.
		var r := numbers("rise")
		var up := lerpf(r[2], r[3], share)
		lens.fov = r[6]
		lens.global_position = home + Vector3(r[0], up, -r[1])
		lens.rotation = Vector3(-deg_to_rad(r[5]), -deg_to_rad(r[4]), 0.0)
	elif arg("top") != "":
		# Straight down: metres east and north of the car, and metres across.
		var o := numbers("top")
		lens.projection = Camera3D.PROJECTION_ORTHOGONAL
		lens.keep_aspect = Camera3D.KEEP_WIDTH
		lens.size = o[2]
		var at := home + Vector3(o[0], 400.0, -o[1])
		lens.global_transform = Transform3D(Basis(Vector3.RIGHT, -PI / 2), at)
	else:
		beside(delta)


## Beside the car, at both ends of the clip: degrees from behind it, metres up
## and away. Then field of view, and how far ahead of it and above it to look.
func beside(delta: float) -> void:
	var n := numbers("cam")
	var turn := deg_to_rad(lerpf(n[0], n[3], share))
	var height := lerpf(n[1], n[4], share)
	var away := lerpf(n[2], n[5], share)
	var flat := -car.global_basis.z
	flat.y = 0.0
	# A parked car is moved to its place after the start: no easing there.
	var ease := 1.0 if arg("park") != "" else 1.0 - exp(-2.5 * delta)
	heading = heading.lerp(flat.normalized(), ease).normalized()
	var at := car.global_position
	var from := at + (Basis(Vector3.UP, -turn) * -heading) * away + Vector3.UP * height
	lens.fov = n[6]
	var ahead := heading * (n[7] if n.size() > 7 else 0.0)
	var above := Vector3.UP * (n[8] if n.size() > 8 else 0.8)
	lens.look_at_from_position(from, at + ahead + above)
