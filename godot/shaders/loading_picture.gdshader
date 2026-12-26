// A picture in two layers. The scene and the car drift apart slowly, so the
// picture gets depth although both are flat.
shader_type canvas_item;

uniform sampler2D scene : source_color, filter_linear, repeat_disable;
uniform sampler2D car : source_color, filter_linear, repeat_disable;
// Width by height of the place it is drawn in.
uniform float shape = 1.7778;
// Where in its drift the picture is, from -1 to 1.
uniform float moment = 0.0;
// Part of the width the car travels; the scene goes the other way.
uniform float drift = 0.02;
uniform float opacity = 1.0;

const float PICTURE_SHAPE = 1.7778;
// Room around the scene, so its edge never comes into view.
const float SCENE_ZOOM = 1.05;

void fragment() {
	// Fill the place without stretching.
	vec2 at = UV - 0.5;
	at *= shape > PICTURE_SHAPE ? vec2(1.0, PICTURE_SHAPE / shape) : vec2(shape / PICTURE_SHAPE, 1.0);
	vec2 back = at / (SCENE_ZOOM + 0.012 * moment) + vec2(0.35 * drift * moment, 0.0);
	vec2 front = at / (1.03 + 0.025 * moment) - vec2(drift * moment, 0.0);
	vec3 color = texture(scene, back + 0.5).rgb;
	vec4 over = texture(car, front + 0.5);
	COLOR = vec4(mix(color, over.rgb, over.a), opacity);
}
