// The same glass from the driver's seat: drops bend what is behind them. This
// copies the picture, so only the car with the camera in it uses it.
shader_type spatial;
render_mode blend_premul_alpha, cull_disabled, depth_draw_never, shadows_disabled;

#define BENDS_LIGHT

#include "car_glass.gdshaderinc"
