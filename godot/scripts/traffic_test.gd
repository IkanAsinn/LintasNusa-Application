extends Node
## Lets the player stand in the traffic and drive into somebody.
## godot --headless --path godot --fixed-fps 60 res://scenes/traffic_test.tscn -- --traffic=3

@onready var world: DriveWorld = $Drive/World

var _failures := 0


func _ready() -> void:
	world.use_language("id")
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	var first: Dictionary = world.traffic()
	_check("others are on the road", first.count >= 25 and first.fastest > 5.0)
	var near := 0
	var off_lane := 0.0
	for i in 60:
		await _seconds(0.5)
		var now: Dictionary = world.traffic()
		near = maxi(near, now.near)
		off_lane = maxf(off_lane, now.off_lane)
	_check("some of them come by", near >= 2)
	_check("the ground is where their lanes are", off_lane < 0.35)
	var quiet: Dictionary = world.traffic()
	_check("nobody drives into a parked car", quiet.hits == 0 and quiet.count >= 25)

	var hit := quiet
	for i in 5:
		# In a bend the car goes straight on and misses.
		if hit.hits == quiet.hits and world.ram(14.0):
			await _seconds(2.0)
			hit = world.traffic()
	_check("whoever is hit is on its own", hit.hits >= 1 and hit.adrift >= 1)
	_check("the player's car survives it", world.hud().speed_kmh < 120.0 and world.hud().altitude > 0.0)
	var left := 40
	while left > 0 and world.traffic().adrift > 0:
		left -= 1
		await _seconds(1.0)
	_check("and drives on or is gone later", left > 0)
	print("traffic test: ", "passed" if _failures == 0 else "%d failed" % _failures)
	get_tree().quit(1 if _failures > 0 else 0)


func _check(what: String, ok: bool) -> void:
	print("ok    " if ok else "FAILED", " ", what)
	if not ok:
		_failures += 1
		print("      ", world.traffic(), " ", world.hud())


func _seconds(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, true).timeout
