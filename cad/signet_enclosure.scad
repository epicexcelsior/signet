// Signet desktop instrument — millimetres. See README before printing.
// Print base on its floor, lid flat with engraved face UP. No supports/snaps.
// All top coordinates: left/front corner, viewed from outside, +Y toward rear.
PART = "assembly"; // [assembly,base,lid,layout,coupon]
$fn = 48;

/* [Panel layout — PLACEHOLDERS, measure the actual assembly] */
PERFBOARD_W = 100;
PERFBOARD_L = 80;
OLED_CX = 82;
OLED_CY = 76;
ENCODER_CX = 32;
ENCODER_CY = 34;
TOGGLE_CX = 113;
TOGGLE_CY = 34;
OK_CX = 65;
OK_CY = 32;
DENY_CX = 88;
DENY_CY = 32;

/* [Measured parts — verify before the full shell] */
OLED_WINDOW_W = 57; // optical aperture, NOT module body dimensions
OLED_WINDOW_L = 30;
ENCODER_THREAD_D = 7; // bushing, NOT shaft diameter
TOGGLE_THREAD_D = 6;
BUTTON_CAP_W = 12;
BUTTON_CAP_L = 12;
PERFBOARD_TO_PANEL = 22; // perfboard TOP to lid UNDERSIDE; measure actuator stack
PERFBOARD_THICKNESS = 1.6;
HEADER_STACK_H = 8.5; // perfboard top to Dabao underside, not in bare STEP
PERFBOARD_HOLE_INSET = 3; // drill ONLY on removed, unwired board; inspect copper
PERFBOARD_X = 2.8; // USB end flush to left cavity wall
PERFBOARD_Y = 17;
DABAO_Y = 48; // board lower-width edge in top-face coordinates

/* [Print and envelope] */
TILT = 20;
CLEARANCE = 0.4; // total diametral/width allowance, 0.2 per side
WALL = 2.4;
FLOOR = 2.4;
LID_T = 2.4;
FRONT_H = 30;
CORNER_R = 5;
CASE_W = max(134, PERFBOARD_X + PERFBOARD_W + 15);
FACE_L = max(122, PERFBOARD_Y + PERFBOARD_L + 25); // rear gap includes tilted board offset
CASE_L = FACE_L*cos(TILT);
REAR_H = FRONT_H + FACE_L*sin(TILT);
SCREW_INSET = 7;
BOSS_D = 10;
M3_PILOT_D = 2.7; // thread-forming trial in PLA; hand tighten only
M3_CLEAR_D = 3 + CLEARANCE;
M3_ENGAGEMENT = 10;
LABEL_DEPTH = 0.6;

/* [Expansion and sound] */
EXPANSION_PORT = false; // false leaves a closed wall; true opens 1x4 cable bay
EXPANSION_CY = 88;
EXPANSION_W = 13;
PIEZO_CX = 27;
PIEZO_CY = 84;

/* [Dabao STEP nominal — do not substitute for socket measurements] */
DABAO_L = 41;
DABAO_W = 21;
DABAO_PCB_T = 1.6; // KiCad finished board; STEP substrate is 1.51
DABAO_USB_CY = 10.525; // across PCB width from X=121.5 source edge
// USB Z and mouth setback are documented in dabao_dimensions.md.
// The generous cable cutout intentionally accommodates the model shell + plug.
USB_Z_ABOVE_DABAO_BOTTOM = 3.190; // STEP front shell rim centre, not socket stack
USB_PORT_W = 15; // across Y: verify the actual cable overmould
USB_PORT_H = 10;
USB_LOCAL_Y = DABAO_Y + DABAO_USB_CY;
USB_LOCAL_Z = -PERFBOARD_TO_PANEL + HEADER_STACK_H + USB_Z_ABOVE_DABAO_BOTTOM;
SCREWS = [[SCREW_INSET,SCREW_INSET], [CASE_W-SCREW_INSET,SCREW_INSET],
          [SCREW_INSET,FACE_L-SCREW_INSET], [CASE_W-SCREW_INSET,FACE_L-SCREW_INSET]];
BOARD_HOLES = [[PERFBOARD_X+PERFBOARD_HOLE_INSET,PERFBOARD_Y+PERFBOARD_HOLE_INSET],
 [PERFBOARD_X+PERFBOARD_W-PERFBOARD_HOLE_INSET,PERFBOARD_Y+PERFBOARD_HOLE_INSET],
 [PERFBOARD_X+PERFBOARD_HOLE_INSET,PERFBOARD_Y+PERFBOARD_L-PERFBOARD_HOLE_INSET],
 [PERFBOARD_X+PERFBOARD_W-PERFBOARD_HOLE_INSET,PERFBOARD_Y+PERFBOARD_L-PERFBOARD_HOLE_INSET]];

assert(PERFBOARD_TO_PANEL > HEADER_STACK_H + 6, "Dabao socket/component clearance too small");
assert(PERFBOARD_X >= WALL + CLEARANCE/2, "Perfboard crosses the left wall");
assert(PERFBOARD_X+PERFBOARD_W < CASE_W-WALL, "Perfboard crosses right wall");
assert(PERFBOARD_Y > WALL && PERFBOARD_Y+PERFBOARD_L < FACE_L-WALL, "Perfboard crosses front/rear wall");
assert(FRONT_H + PERFBOARD_Y*sin(TILT) - (PERFBOARD_TO_PANEL+PERFBOARD_THICKNESS)*cos(TILT) > FLOOR+4,
       "Raise FRONT_H: perfboard/underside wiring reaches the floor");

module face_frame() { translate([0,0,FRONT_H]) rotate([TILT,0,0]) children(); }
module outline_2d(w=CASE_W,l=FACE_L,r=CORNER_R) {
    translate([r,r]) offset(r=r) square([w-2*r,l-2*r]);
}
module wedge() {
    // Convex side profile extruded horizontally; all walls rise from the bed.
    rotate([90,0,90]) linear_extrude(CASE_W)
        polygon([[0,0],[CASE_L,0],[CASE_L,REAR_H],[0,FRONT_H]]);
}
module bushing_cut(d,h) {
    translate([0,0,-1]) cylinder(h=h,d=d+CLEARANCE);
}
module cap_cut(h) {
    translate([0,0,-1]) linear_extrude(h)
        square([BUTTON_CAP_W+CLEARANCE,BUTTON_CAP_L+CLEARANCE],center=true);
}
module top_cuts(h) {
    translate([OLED_CX,OLED_CY,-1]) linear_extrude(h)
        square([OLED_WINDOW_W+CLEARANCE,OLED_WINDOW_L+CLEARANCE],center=true);
    translate([ENCODER_CX,ENCODER_CY]) bushing_cut(ENCODER_THREAD_D,h);
    translate([TOGGLE_CX,TOGGLE_CY]) bushing_cut(TOGGLE_THREAD_D,h);
    for (p=[[OK_CX,OK_CY],[DENY_CX,DENY_CY]])
        translate(p) cap_cut(h);
}
// One loose control at a time. Square opening on the right identifies orientation.
module control_coupon() {
    pitch = max(ENCODER_THREAD_D,TOGGLE_THREAD_D,BUTTON_CAP_W,BUTTON_CAP_L)+8;
    difference() {
        linear_extrude(LID_T) outline_2d(3*pitch,pitch,3);
        translate([pitch/2,pitch/2]) bushing_cut(ENCODER_THREAD_D,LID_T+2);
        translate([1.5*pitch,pitch/2]) bushing_cut(TOGGLE_THREAD_D,LID_T+2);
        translate([2.5*pitch,pitch/2]) cap_cut(LID_T+2);
    }
}
module engraved_label(s,x,y,t=LID_T) {
    translate([x,y,t-LABEL_DEPTH]) linear_extrude(LABEL_DEPTH+0.1)
        text(s,size=3.5,font="Liberation Sans:style=Bold",halign="center",valign="center");
}
module lid() {
    difference() {
        linear_extrude(LID_T) outline_2d();
        top_cuts(LID_T+2);
        for(p=SCREWS) translate([p[0],p[1],-1]) cylinder(h=LID_T+2,d=M3_CLEAR_D);
        for(i=[-2:2]) translate([PIEZO_CX+i*2.4,PIEZO_CY,-1])
            linear_extrude(LID_T+2) square([1.2,9-abs(i)*2],center=true);
        engraved_label("OK",OK_CX,OK_CY-12);
        engraved_label("DENY",DENY_CX,DENY_CY-12);
        engraved_label("STOP",TOGGLE_CX,TOGGLE_CY-12);
        engraved_label("SIGNET",21,FACE_L-11);
    }
}
module fit_wafer() {
    difference() {
        linear_extrude(2) outline_2d();
        top_cuts(4);
    }
}
module case_posts() {
    for(p=SCREWS) {
        py=p[1]*cos(TILT);
        translate([p[0],py,FLOOR-0.1]) cylinder(h=REAR_H,d=BOSS_D);
    }
}
module board_posts() {
    for(p=BOARD_HOLES) {
        // Perfboard parallel to faceplate; top cut follows its underside.
        intersection() {
            face_frame() translate([p[0],p[1],-PERFBOARD_TO_PANEL-PERFBOARD_THICKNESS-100])
                cylinder(h=100,d=7);
            translate([0,0,FLOOR-0.1]) cube([CASE_W,CASE_L,REAR_H]);
        }
    }
}
module base() {
    difference() {
        intersection() {
            wedge();
            union() {
                difference() {
                    linear_extrude(REAR_H) outline_2d(CASE_W,CASE_L);
                    translate([WALL,WALL,FLOOR]) linear_extrude(REAR_H)
                        outline_2d(CASE_W-2*WALL,CASE_L-2*WALL,max(1,CORNER_R-WALL));
                }
                case_posts();
                board_posts();
            }
        }
        for(p=SCREWS) face_frame()
            translate([p[0],p[1],-M3_ENGAGEMENT]) cylinder(h=M3_ENGAGEMENT+1,d=M3_PILOT_D);
        for(p=BOARD_HOLES) face_frame()
            translate([p[0],p[1],-PERFBOARD_TO_PANEL-PERFBOARD_THICKNESS-7])
                cylinder(h=8,d=M3_PILOT_D);
        // Open-top notch avoids a horizontal bridge/roof on the side wall.
        face_frame() translate([-1,USB_LOCAL_Y-USB_PORT_W/2,USB_LOCAL_Z-USB_PORT_H/2])
            cube([WALL+5,USB_PORT_W,REAR_H]);
        if(EXPANSION_PORT) face_frame()
            translate([CASE_W-WALL-1,EXPANSION_CY-EXPANSION_W/2,-PERFBOARD_TO_PANEL])
                cube([WALL+5,EXPANSION_W,REAR_H]);
    }
}
module assembly() {
    color([0.88,0.86,0.79]) base();
    color([0.97,0.95,0.88]) face_frame() lid();
    // Transparent references are preview only; never included in an STL.
    %face_frame() translate([PERFBOARD_X,PERFBOARD_Y,-PERFBOARD_TO_PANEL-PERFBOARD_THICKNESS])
        color("green") cube([PERFBOARD_W,PERFBOARD_L,PERFBOARD_THICKNESS]);
    %face_frame() translate([PERFBOARD_X,DABAO_Y,-PERFBOARD_TO_PANEL+HEADER_STACK_H])
        color("blue") cube([DABAO_L,DABAO_W,DABAO_PCB_T]);
}

if(PART=="base") base();
else if(PART=="coupon") control_coupon();
else if(PART=="lid") lid();
else if(PART=="layout") { base(); translate([CASE_W+15,0,0]) lid(); }
else if(PART=="assembly") assembly();
else assert(false,"PART must be assembly, base, lid, coupon or layout");
