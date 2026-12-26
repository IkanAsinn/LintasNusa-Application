// Window panes of the ferry and the terminal, with a film of salt. COLOR.r is
// how much one sees through them: 1 clear, 0 dark film.
shader_type spatial;
render_mode blend_mix, cull_disabled, depth_draw_never, shadows_disabled;

#include "surface.gdshaderinc"

global uniform float night;

varying vec3 place;
varying vec3 facing;

void vertex() {
	place = VERTEX;
	facing = NORMAL;
}

void fragment() {
	vec2 metres = vec2(abs(facing.x) > abs(facing.z) ? place.z : place.x, place.y);
	float salt = texture(surface_noise, metres / 1.7).g * 0.6 + texture(surface_noise, metres * vec2(1.4, 0.10)).r * 0.4;
	salt = smoothstep(0.35, 0.90, salt);
	float ahead = abs(dot(normalize(NORMAL), normalize(VIEW)));
	float mirror = 0.04 + 0.96 * pow(1.0 - ahead, 5.0);
	float film = mix(0.72, 0.20, COLOR.r) + 0.12 * salt;
	ALBEDO = mix(vec3(0.010, 0.018, 0.018), vec3(0.34, 0.36, 0.36), salt * 0.30);
	ALPHA = clamp(film + mirror, 0.0, 1.0);
	ROUGHNESS = 0.05 + 0.18 * salt;
	SPECULAR = FRONT_FACING ? 0.65 : 0.10;
	AO = FRONT_FACING ? 1.0 : 0.2;
	AO_LIGHT_AFFECT = 0.0;
}
