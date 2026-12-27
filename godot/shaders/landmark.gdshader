// Landmarks, seen near and from kilometres away. UV2.x = layer, and behind it
// how much light of the floodlights arrives; UV2.y = kind of surface as in
// building.gdshader: 1 painted metal, 4 floor tiles, 12 lamp, 16 window glass;
// 2 is a pond.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
// Metal halide lamps, a little warmer than white.
uniform vec3 flood = vec3(1.0, 0.86, 0.62);
uniform float flood_energy = 0.8;

varying vec3 place;
varying vec3 facing;
varying flat int kind;

void vertex() {
	place = VERTEX;
	facing = NORMAL;
	kind = int(round(UV2.y * 16.0));
}

void fragment() {
	float light = clamp((fract(UV2.x * 8.0) - 0.03) / 0.94, 0.0, 1.0);
	bool upright = abs(facing.y) < 0.6;
	float across = abs(facing.x) > abs(facing.z) ? place.z : place.x;
	vec3 albedo = COLOR.rgb * COLOR.rgb;
	// Sun, rain and sea air: paint fades unevenly and dirt runs down.
	float fade = texture(surface_noise, place.xz / 9.0 + place.y / 13.0).g;
	float grime = texture(surface_noise, upright ? vec2(across / 6.0, place.y / 17.0) : place.xz / 7.0).r;
	float run = texture(surface_noise, vec2(across * 0.29, place.y * 0.045)).g;
	albedo *= 0.86 + 0.20 * fade;
	if (upright) {
		albedo *= mix(vec3(1.0), vec3(0.62, 0.58, 0.50), smoothstep(0.55, 0.95, run * 0.7 + grime * 0.4) * 0.65);
	}
	float roughness = 0.42 + 0.25 * grime;
	float specular = 0.45;
	vec2 slope = vec2(0.0);
	if (kind == 4) {
		// Slabs of half a metre.
		vec2 cell = place.xz / 0.5;
		vec2 pixel = max(fwidth(cell), vec2(0.03));
		vec2 line = smoothstep(vec2(0.0), pixel, abs(fract(cell + 0.5) - 0.5) - 0.012);
		float shade = fract(sin(dot(floor(cell), vec2(12.99, 78.23))) * 43758.5);
		albedo *= (0.88 + 0.14 * shade) * mix(0.6, 1.0, line.x * line.y);
	}
	if (kind == 2) {
		albedo = COLOR.rgb * COLOR.rgb;
		roughness = 0.07;
		specular = 0.5;
	}
	AO = COLOR.a;
	albedo *= mix(vec3(1.12, 1.0, 0.84), vec3(1.0), COLOR.a);
	apply_water(albedo, roughness, slope, 0.5, 0.0);
	EMISSION = albedo * flood * light * flood_energy * night;
	if (kind == 12) {
		albedo = vec3(0.8);
		EMISSION = COLOR.rgb * mix(0.2, 3.0, night);
	} else if (kind == 16) {
		albedo = vec3(0.014, 0.018, 0.021);
		roughness = 0.08;
		specular = 0.6;
		// Some of the rooms have a light on.
		float lit = step(0.45, fract(sin(dot(floor(place / 2.9), vec3(12.99, 78.23, 37.7))) * 4375.85));
		EMISSION = vec3(1.0, 0.70, 0.36) * lit * night * 0.55;
	}
	ALBEDO = albedo;
	ROUGHNESS = roughness;
	SPECULAR = specular;
}
