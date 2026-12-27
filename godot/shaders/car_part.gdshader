// Plain parts: colour per vertex, roughness and metal in UV2. A roughness of 0
// takes the paint of the car, and the bright alloy of the rims their own. A metal
// of -1 is the jacket of a rider and -2 the trousers.
shader_type spatial;

#include "coat.gdshaderinc"

global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;
uniform vec3 rims : source_color = vec3(0.80, 0.81, 0.82);
uniform vec3 jacket : source_color = vec3(0.2);
uniform vec3 trousers : source_color = vec3(0.2);

varying vec3 place;
varying vec3 facing;

void vertex() {
	place = VERTEX;
	facing = NORMAL;
}

void fragment() {
	ALBEDO = COLOR.rgb;
	ROUGHNESS = UV2.x;
	METALLIC = max(UV2.y, 0.0);
	if (UV2.y < -0.5) {
		ALBEDO = UV2.y > -1.5 ? jacket : trousers;
	}
	SPECULAR = 0.4;
	if (UV2.x < 0.01) {
		float metal, rough, lacquer;
		vec3 color;
		coat(place, normalize(facing), abs(dot(normalize(VIEW), NORMAL)), surface_noise, color, metal, rough, lacquer);
		ALBEDO = color;
		METALLIC = metal;
		ROUGHNESS = rough;
		CLEARCOAT = lacquer;
		CLEARCOAT_ROUGHNESS = 0.03;
	} else if (UV2.x < 0.28 && abs(UV2.y - 0.85) < 0.03) {
		ALBEDO = rims;
	}
}
