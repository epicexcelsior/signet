// Signet Hero v3 | millimetres | v2 mechanical interface
// Print individual parts as exported, no supports. Assembly is a display preview.
PART="assembly"; // [assembly,base,lid,plunger_allow,plunger_deny,desk_stand,section_x,section_y,xray,wafer,coupon]
$fn=48;
CASE_W=130;
CASE_L=154;
WALL=2.4;
FLOOR=2.4;
LID_T=2.4;
M3_PILOT_D=2.7;
M3_CLEAR_D=3.4;
BOARD_PILOT_D=M3_PILOT_D;
PERFBOARD_W=90;
PERFBOARD_L=70;
PERFBOARD_THICKNESS=1.2;
BOARD_HOLE_INSET=3;
PERFBOARD_X=2.8;
PERFBOARD_Y=17;
POST_H=7;
PERFBOARD_TO_PANEL=24;
HEADER_STACK_H=12;
DABAO_OFFSET_X=6.8; // provisional col 1 setback, use 0 for flush PCB
DABAO_Y=44.04;
USB_PORT_W=15;
USB_PORT_H=10; // centred plug envelope, notch continues through rim
BUTTON_H=5.5;
OK_CX=60.50;
OK_CY=30.41;
BUTTON_PITCHES=7;
CAP_W=12;
CAP_CLEAR=0.4;
FLANGE_W=15;
FLANGE_H=1.6;
PROTRUSION=2.5;
ENCODER_CX=28;
ENCODER_CY=30.5;
ENCODER_THREAD_D=7;
ENCODER_CLEAR=0.4;
ENCODER_DEPTH=16;
TOGGLE_CX=112;
TOGGLE_CY=30.5;
TOGGLE_THREAD_D=6;
TOGGLE_CLEAR=0.4;
TOGGLE_DEPTH=25;
PIEZO_CX=27.48;
PIEZO_CY=76.13;
PIEZO_H=10;
OLED_CX=65;
OLED_CY=117;
OLED_W=70;
OLED_L=50;
OLED_T=1.6;
OLED_SEAT_H=10; // above floor, four 4x7 lands, use insulating double-sided pads
PAD_T=0.5;
EDGE_PLAY=0.5;
GLASS_DY=-2.5;
GLASS_H=3;
OLED_WINDOW_W=59;
OLED_WINDOW_L=33;
DUPONT_H=18; // includes header and wire bend, verify on bench

B=FLOOR+POST_H;
P=B+PERFBOARD_THICKNESS;
H=P+PERFBOARD_TO_PANEL;
D=P+HEADER_STACK_H;
DX=PERFBOARD_X+DABAO_OFFSET_X;
UY=DABAO_Y+10.525;
UZ=D+3.19;
S=FLOOR+OLED_SEAT_H;
O=S+PAD_T+OLED_T;
K=P+BUTTON_H;
KEY_H=H+LID_T+PROTRUSION-K;
DENY_CX=OK_CX+2.54*BUTTON_PITCHES;
keys=[OK_CX,DENY_CX];
screws=[for(x=[7,CASE_W-7],y=[7,CASE_L-7]) [x,y]];
holes=[for(x=[BOARD_HOLE_INSET,PERFBOARD_W-BOARD_HOLE_INSET],
           y=[BOARD_HOLE_INSET,PERFBOARD_L-BOARD_HOLE_INSET]) [PERFBOARD_X+x,PERFBOARD_Y+y]];
assert(H-O>=max(14,DUPONT_H) && H-UZ>=USB_PORT_H/2);
assert(PERFBOARD_X>WALL && OLED_CY-OLED_L/2-EDGE_PLAY-2>PERFBOARD_Y+PERFBOARD_L);
assert(TOGGLE_CX-7>PERFBOARD_X+PERFBOARD_W && H-TOGGLE_DEPTH>FLOOR);
assert(PERFBOARD_TO_PANEL>ENCODER_DEPTH && DENY_CX-OK_CX>FLANGE_W && FLANGE_W>CAP_W+CAP_CLEAR);
assert(POST_H>=6 && KEY_H>FLANGE_H && H-K>FLANGE_H);
echo(stack=[B,P,H,D,DX,UY,UZ,S,O,K,KEY_H,DENY_CX]);
module rect(x,y,z,w,l,h) {translate([x-w/2,y-l/2,z]) cube([w,l,h]);}
module rod(x,y,z,d,h) {translate([x,y,z]) cylinder(d=d,h=h);}
module slab(h,i=0) {
 translate([5,5]) linear_extrude(h) offset(r=5-i) square([CASE_W-10,CASE_L-10]);
}
module cradle(){
 // Open channels between corner seats leave routes for leads and underside parts.
 for(i=[-1,1],j=[-1,1])
 translate([OLED_CX+i*OLED_W/2,OLED_CY+j*OLED_L/2,FLOOR-.1]) scale([i,j,1]){
    translate([-4,-7,0]) cube([6+EDGE_PLAY,9+EDGE_PLAY,OLED_SEAT_H+.1]);
    translate([EDGE_PLAY,-7,0]) cube([2,9+EDGE_PLAY,OLED_SEAT_H+4]);
    translate([-4,EDGE_PLAY,0]) cube([5+EDGE_PLAY,2,OLED_SEAT_H+4]);
 }
}
module base(){
 difference(){
  union(){
   difference(){slab(H); translate([0,0,FLOOR]) slab(H,WALL);}
   for(p=screws) translate(p) cylinder(d=10,h=H);
   for(p=holes) translate(p) cylinder(d=6.4,h=B);
   cradle();
  }
  // Fluting runs through the full height so there is no roof.
  for(x=[0,CASE_W],y=[84:4:116]) rod(x,y,-1,1.2,H+2);
  for(p=screws) translate(p) rod(0,0,H-10,M3_PILOT_D,11);
  for(p=holes) translate(p) rod(0,0,B-6,BOARD_PILOT_D,7);
  translate([-1,UY-USB_PORT_W/2,UZ-USB_PORT_H/2]) cube([WALL+2,USB_PORT_W,H]);
 }
}
module apertures(e,t,k,h){
 translate(e) rod(0,0,-1,ENCODER_THREAD_D+ENCODER_CLEAR,h+2);
 translate(t) rod(0,0,-1,TOGGLE_THREAD_D+TOGGLE_CLEAR,h+2);
 for(x=k) translate(x) rect(0,0,-1,CAP_W+CAP_CLEAR,CAP_W+CAP_CLEAR,h+2);
}
// Original contours sampled from docs/brand/cipher.svg and cipher-lockup.svg.
module cipher(){polygon([[103.0, 8.0], [100.209, 12.174], [97.232, 15.712], [94.063, 18.638], [90.696, 20.976], [87.125, 22.75], [83.344, 23.984], [79.347, 24.702], [75.128, 24.928], [70.681, 24.686], [66.0, 24.0], [61.113, 23.307], [56.664, 23.016], [52.671, 23.109], [49.152, 23.568], [46.125, 24.375], [43.608, 25.512], [41.619, 26.961], [40.176, 28.704], [39.297, 30.723], [39.0, 33.0], [39.765, 36.045], [41.4, 38.64], [43.815, 40.875], [46.92, 42.84], [50.625, 44.625], [54.84, 46.32], [59.475, 48.015], [64.44, 49.8], [69.645, 51.765], [75.0, 54.0], [79.885, 56.248], [84.32, 58.784], [88.275, 61.596], [91.72, 64.672], [94.625, 68.0], [96.96, 71.568], [98.695, 75.364], [99.8, 79.376], [100.245, 83.592], [100.0, 88.0], [98.378, 94.289], [95.424, 99.912], [91.306, 104.803], [86.192, 108.896], [80.25, 112.125], [73.648, 114.424], [66.554, 115.727], [59.136, 115.968], [51.562, 115.081], [44.0, 113.0], [40.458, 112.007], [37.024, 111.416], [33.686, 111.209], [30.432, 111.368], [27.25, 111.875], [24.128, 112.712], [21.054, 113.861], [18.016, 115.304], [15.002, 117.023], [12.0, 119.0], [14.762, 114.554], [17.656, 110.792], [20.694, 107.678], [23.888, 105.176], [27.25, 103.25], [30.792, 101.864], [34.526, 100.982], [38.464, 100.568], [42.618, 100.586], [47.0, 101.0], [52.541, 101.664], [57.728, 101.872], [62.507, 101.648], [66.824, 101.016], [70.625, 100.0], [73.856, 98.624], [76.463, 96.912], [78.392, 94.888], [79.589, 92.576], [80.0, 90.0], [79.235, 87.143], [77.6, 84.544], [75.185, 82.161], [72.08, 79.952], [68.375, 77.875], [64.16, 75.888], [59.525, 73.949], [54.56, 72.016], [49.355, 70.047], [44.0, 68.0], [38.331, 65.51], [33.328, 62.84], [28.997, 59.99], [25.344, 56.96], [22.375, 53.75], [20.096, 50.36], [18.513, 46.79], [17.632, 43.04], [17.459, 39.11], [18.0, 35.0], [19.62, 28.794], [22.56, 23.392], [26.64, 18.818], [31.68, 15.096], [37.5, 12.25], [43.92, 10.304], [50.76, 9.282], [57.84, 9.208], [64.98, 10.106], [72.0, 12.0], [75.271, 13.049], [78.488, 13.792], [81.657, 14.223], [84.784, 14.336], [87.875, 14.125], [90.936, 13.584], [93.973, 12.707], [96.992, 11.488], [99.999, 9.921], [103.0, 8.0]]);}
module signature(){translate([-200,-56]){translate([12.75,20.2]) scale(.574) cipher();
polygon([[100.17, 83.41], [107.91, 84.62], [107.91, 87.0], [83.83, 87.0], [83.83, 84.62], [91.55, 83.41], [91.55, 30.31], [83.83, 29.14], [83.83, 26.77], [107.91, 26.77], [107.91, 29.14], [100.17, 30.31]]);
polygon([[175.32, 83.86], [174.2721, 84.1963], [173.2163, 84.5214], [172.1526, 84.8352], [171.081, 85.1381], [170.0012, 85.43], [168.9134, 85.7111], [167.8175, 85.9816], [166.7133, 86.2414], [165.6008, 86.4909], [164.48, 86.73], [163.3493, 86.955], [162.2013, 87.1561], [161.036, 87.3333], [159.8534, 87.4866], [158.6538, 87.6162], [157.437, 87.7222], [156.2031, 87.8044], [154.9523, 87.8631], [153.6846, 87.8983], [152.4, 87.91], [149.5368, 87.8308], [146.8031, 87.5933], [144.1989, 87.1975], [141.7242, 86.6434], [139.3787, 85.9313], [137.1626, 85.061], [135.0758, 84.0326], [133.1181, 82.8463], [131.2895, 81.5021], [129.59, 80.0], [128.0369, 78.3503], [126.6475, 76.5691], [125.4218, 74.6564], [124.3598, 72.6122], [123.4612, 70.4363], [122.7262, 68.1286], [122.1547, 65.6893], [121.7465, 63.1181], [121.5016, 60.415], [121.42, 57.58], [121.4992, 54.4975], [121.7368, 51.5741], [122.1328, 48.8098], [122.6872, 46.2046], [123.4, 43.7587], [124.2712, 41.4722], [125.3008, 39.3449], [126.4888, 37.3771], [127.8352, 35.5688], [129.34, 33.92], [130.9981, 32.432], [132.8044, 31.1002], [134.7589, 29.9245], [136.8616, 28.9053], [139.1125, 28.0425], [141.5116, 27.3363], [144.0589, 26.7869], [146.7544, 26.3942], [149.5981, 26.1586], [152.59, 26.08], [154.7725, 26.107], [156.9401, 26.188], [159.0928, 26.323], [161.2306, 26.512], [163.3537, 26.755], [165.4622, 27.052], [167.5559, 27.403], [169.6351, 27.808], [171.6998, 28.267], [173.75, 28.78], [173.75, 41.72], [170.73, 41.72], [169.53, 34.27], [168.894, 33.8392], [168.2338, 33.4288], [167.5495, 33.0388], [166.8407, 32.6692], [166.1075, 32.32], [165.3497, 31.9912], [164.5671, 31.6828], [163.7598, 31.3948], [162.9274, 31.1272], [162.07, 30.88], [161.2009, 30.6493], [160.3218, 30.4431], [159.4329, 30.2614], [158.5343, 30.1042], [157.6262, 29.9713], [156.7089, 29.8626], [155.7824, 29.7783], [154.847, 29.7181], [153.9028, 29.682], [152.95, 29.67], [150.7108, 29.7387], [148.5952, 29.9447], [146.6032, 30.288], [144.7348, 30.7686], [142.99, 31.3863], [141.3688, 32.141], [139.8712, 33.0329], [138.4972, 34.0617], [137.2468, 35.2274], [136.12, 36.53], [135.1081, 37.9709], [134.2025, 39.5574], [133.4032, 41.2896], [132.7102, 43.1671], [132.1238, 45.19], [131.6438, 47.3581], [131.2703, 49.6712], [131.0035, 52.1294], [130.8434, 54.7323], [130.79, 57.48], [130.8449, 60.0678], [131.0096, 62.5273], [131.2841, 64.8585], [131.6684, 67.0614], [132.1625, 69.1363], [132.7664, 71.083], [133.4801, 72.9016], [134.3036, 74.5923], [135.2369, 76.1551], [136.28, 77.59], [137.4278, 78.8923], [138.6811, 80.0573], [140.0399, 81.085], [141.5042, 81.9754], [143.0738, 82.7287], [144.7486, 83.345], [146.5288, 83.8241], [148.4141, 84.1663], [150.4045, 84.3716], [152.5, 84.44], [153.2593, 84.431], [154.0253, 84.4041], [154.798, 84.3593], [155.5774, 84.2966], [156.3638, 84.2163], [157.157, 84.1182], [157.9571, 84.0024], [158.7643, 83.8691], [159.5786, 83.7183], [160.4, 83.55], [161.2082, 83.3664], [161.9768, 83.1756], [162.7058, 82.9776], [163.3952, 82.7724], [164.045, 82.56], [164.6552, 82.3404], [165.2258, 82.1136], [165.7568, 81.8796], [166.2482, 81.6384], [166.7, 81.39], [166.7, 64.27], [158.96, 63.09], [158.96, 60.67], [181.2, 60.67], [181.2, 63.09], [175.32, 64.27]]);
polygon([[243.77, 30.31], [235.67, 29.14], [235.67, 26.77], [256.2, 26.77], [256.2, 29.14], [248.48, 30.31], [248.48, 87.0], [244.12, 87.0], [206.97, 32.83], [206.97, 83.41], [215.06, 84.62], [215.06, 87.0], [194.53, 87.0], [194.53, 84.62], [202.25, 83.41], [202.25, 30.31], [194.53, 29.14], [194.53, 26.77], [212.77, 26.77], [243.77, 71.36]]);
polygon([[267.77, 84.62], [275.49, 83.41], [275.49, 30.31], [267.77, 29.14], [267.77, 26.77], [312.96, 26.77], [312.96, 41.17], [309.99, 41.17], [308.55, 31.44], [307.5, 31.3176], [306.3601, 31.2083], [305.1303, 31.1121], [303.8106, 31.029], [302.4013, 30.9588], [300.9022, 30.9014], [299.3134, 30.857], [297.6351, 30.8253], [295.8673, 30.8063], [294.01, 30.8], [284.16, 30.8], [284.16, 54.34], [300.43, 54.34], [301.82, 47.16], [304.7, 47.16], [304.7, 65.66], [301.82, 65.66], [300.43, 58.39], [284.16, 58.39], [284.16, 82.95], [296.02, 82.95], [298.2589, 82.9428], [300.3377, 82.9212], [302.2564, 82.8852], [304.015, 82.8348], [305.6137, 82.77], [307.0526, 82.6908], [308.3315, 82.5972], [309.4507, 82.4892], [310.4102, 82.3668], [311.21, 82.23], [313.77, 71.09], [316.73, 71.09], [315.88, 87.0], [267.77, 87.0]]);
polygon([[339.87, 87.0], [339.87, 84.62], [349.43, 83.41], [349.43, 30.62], [347.13, 30.62], [344.9307, 30.629], [342.8749, 30.656], [340.9626, 30.701], [339.1938, 30.764], [337.5687, 30.845], [336.0874, 30.944], [334.7497, 31.061], [333.5559, 31.196], [332.506, 31.349], [331.6, 31.52], [330.38, 40.91], [327.37, 40.91], [327.37, 26.77], [380.38, 26.77], [380.38, 40.91], [377.32, 40.91], [376.12, 31.52], [375.8182, 31.4576], [375.4527, 31.3966], [375.0235, 31.3369], [374.5306, 31.2789], [373.9738, 31.2225], [373.353, 31.1679], [372.6684, 31.1153], [371.9197, 31.0646], [371.1069, 31.0162], [370.23, 30.97], [369.3129, 30.9217], [368.3794, 30.8787], [367.4293, 30.841], [366.4625, 30.8086], [365.4787, 30.7812], [364.4779, 30.759], [363.4598, 30.7419], [362.4242, 30.7297], [361.371, 30.7224], [360.3, 30.72], [358.1, 30.72], [358.1, 83.41], [367.66, 84.62], [367.66, 87.0]]);}}
// Stroke lettering, 0.88 mm pens with a 3.5 mm baseline pitch.
function glyph(c)=
 c=="A"?[[[0,0],[1.2,3.3],[2.4,0]],[[.5,1.2],[1.9,1.2]]]:
 c=="L"?[[[0,3.3],[0,0],[2.2,0]]]:
 c=="O"?[[[.6,0],[0,.6],[0,2.7],[.6,3.3],[1.7,3.3],[2.3,2.7],[2.3,.6],[1.7,0],[.6,0]]]:
 c=="W"?[[[0,3.3],[.42,0],[1.35,1.8],[2.28,0],[2.7,3.3]]]:
 c=="D"?[[[0,0],[0,3.3],[1.4,3.3],[2.3,2.5],[2.3,.8],[1.4,0],[0,0]]]:
 c=="E"?[[[2.2,0],[0,0],[0,3.3],[2.2,3.3]],[[0,1.65],[1.8,1.65]]]:
 c=="N"?[[[0,0],[0,3.3],[2.3,0],[2.3,3.3]]]:
 c=="Y"?[[[0,3.3],[1.15,1.65],[2.3,3.3]],[[1.15,1.65],[1.15,0]]]:
 c=="S"?[[[2.2,3.3],[.5,3.3],[0,2.8],[0,2.1],[.5,1.65],[1.8,1.65],[2.3,1.2],[2.3,.5],[1.8,0],[0,0]]]:
 c=="C"?[[[2.2,3.3],[.6,3.3],[0,2.7],[0,.6],[.6,0],[2.2,0]]]:
 c=="T"?[[[0,3.3],[2.3,3.3]],[[1.15,3.3],[1.15,0]]]:
 [[[0,0],[0,3.3],[1.8,3.3],[2.3,2.8],[2.3,2.1],[1.8,1.6],[0,1.6]]];
module legend(s,x,y){
 for(i=[0:len(s)-1],path=glyph(s[i]),j=[1:len(path)-1])
 translate([x+(i-(len(s)-1)/2)*3.75-1.15,y-1.65])
 hull() for(k=[j-1,j]) translate(path[k]) circle(d=.88,$fn=12);
}
module rounded(w,l,r){offset(r=r) square([w-2*r,l-2*r],center=true);}
module marks(){
 translate([70,69]) scale([.169,-.169]) offset(r=1.28,$fn=12) signature();
 legend("ALLOW",OK_CX-1,15);
 legend("DENY",DENY_CX+1,15);
 legend("SELECT",ENCODER_CX,15);
 legend("STOP",TOGGLE_CX,15);
 translate([TOGGLE_CX,25]) difference(){rounded(22,31,5);rounded(20.2,29.2,4.1);}
 translate([ENCODER_CX,ENCODER_CY]) for(i=[-10:10])
  rotate(i*14) translate([-.45,9]) square([.9,i%5==0?3.2:1.75]);
}
module lid(wafer=false){
 h=wafer?2:LID_T;
 difference(){
  if(wafer) slab(h); else hull(){slab(h-.8);translate([0,0,h-.01]) slab(.01,.8);}
  apertures([ENCODER_CX,ENCODER_CY],[TOGGLE_CX,TOGGLE_CY],[for(x=keys)[x,OK_CY]],h);
  rect(OLED_CX,OLED_CY+GLASS_DY,-1,OLED_WINDOW_W,OLED_WINDOW_L,h+2);
  for(p=screws) translate(p) rod(0,0,-1,M3_CLEAR_D,h+2);
  for(i=[-2:2]) rect(PIEZO_CX+2.4*i,PIEZO_CY,-1,1.2,9-2*abs(i),h+2);
  if(!wafer){
   translate([0,0,h-.6]) linear_extrude(.8) marks();
   translate([OLED_CX,OLED_CY+GLASS_DY,h-.8]) hull()
    for(i=[0,1]) translate([0,0,i]) linear_extrude(.01)
     rounded(OLED_WINDOW_W+4+2*i,OLED_WINDOW_L+4+2*i,1.8+i);
  }
 }
}
module key(allow=true){
 linear_extrude(FLANGE_H) rounded(FLANGE_W,FLANGE_W,.7);
 difference(){ hull(){
  linear_extrude(KEY_H-.8) rounded(CAP_W,CAP_W,.7);
  translate([0,0,KEY_H-.01]) linear_extrude(.01) rounded(CAP_W-1.6,CAP_W-1.6,.45);
 }
 if(allow) translate([0,0,KEY_H+19.5]) sphere(r=20,$fn=96); }
}
TILT=20;
SEAT=4;
function height(y)=SEAT+y*tan(TILT);
module seated(){translate([0,0,SEAT]) rotate([TILT,0,0]) children();}
module profile(x,w,pts){
 translate([x,0,0]) rotate([90,0,90]) linear_extrude(w) polygon(pts);
}
module cheek(right){
 // Tapered outside plane x=-11+0.16z. Cut vertically up from the inset plane.
 difference(){
  translate([0,134,0]) rotate([90,0,0]) linear_extrude(24)
   polygon([[-11,0],[-.5,0],[-.5,54],[-2.36,54]]);
  multmatrix([[0,-.16*.154,0,-11+.16*34+.6],[right?.154:-.154,0,0,122],
               [0,-.154,1,34],[0,0,0,1]])
   linear_extrude(100) translate([-57.5,-63.5]) cipher();
 }
}
module stand(){
 for(r=[0,1]) translate([r*CASE_W,0,0]) scale([r?-1:1,1,1]){
  translate([5,-6,0]) cube([6,143,2.4]);
  for(pair=[[0,21],[32,43],[65,77],[96,108],[121,137]])
   let(a=pair[0],b=pair[1]) profile(6,3.2,[[a,0],[b,0],[b,height(b)],[a,height(a)]]);
  profile(5,17,[[-6,0],[0,0],[0,SEAT],[-7*tan(TILT),SEAT+7],[-6,SEAT+7]]);
  cheek(r);
  translate([-3,111,0]) cube([12,22,2.4]);
  translate([7,3,0]) rotate([0,0,-27]) cube([3.2,133,2]);
 }
 for(y=[3,124]) translate([6,y,0]) cube([118,6,2.4]);
}
module face(){
 color("#F4F0EA") lid();
 // Ink fill shown for contrast in the material study.
 color("#692933") translate([0,0,LID_T-.599]) linear_extrude(.02) marks();
}
module hero(){
 color("#692933") stand();
 seated(){
  color("#39343b") base();
  translate([0,0,H]) face();
  hardware();
  color("#aaa4a0") for(p=screws) translate(p) rod(0,0,H+LID_T,5.8,1.3);
 }
}
// Test 0.01 mm inside contact planes to exclude coincident seating surfaces.
// A successful test leaves only a 1 mm reference cube outside the assembly.
module collision(){
 translate([-80,0,0]) cube(1);
 intersection(){
  stand();
  seated() union(){
   translate([0,.01,.01]) cube([CASE_W,CASE_L,H+LID_T+18]);
   translate([-45,UY-7.5,UZ-5]) cube([54,15,10]);
  }
 }
 intersection(){
  union(){base(); translate([0,0,H]) lid();}
  union(){
   translate([PERFBOARD_X,PERFBOARD_Y,B+.01]) cube([PERFBOARD_W,PERFBOARD_L,PERFBOARD_THICKNESS]);
   translate([DX,DABAO_Y,D]) cube([41,21,1.6]);
   translate([0,UY-USB_PORT_W/2+.01,UZ-USB_PORT_H/2+.01]) cube([DX,USB_PORT_W-.02,USB_PORT_H-.02]);
   rect(OLED_CX,OLED_CY,O-OLED_T,OLED_W,OLED_L,OLED_T+GLASS_H);
   rect(OLED_CX,OLED_CY+OLED_L/2-3,O,52,5,DUPONT_H);
   rect(ENCODER_CX,ENCODER_CY,H-ENCODER_DEPTH,16,16,ENCODER_DEPTH-.01);
   rect(TOGGLE_CX,TOGGLE_CY,H-TOGGLE_DEPTH,14,12,TOGGLE_DEPTH-.01);
   rod(PIEZO_CX,PIEZO_CY,P,12,PIEZO_H);
   for(x=keys) translate([x,OK_CY,K]) key(x==OK_CX);
  }
 }
}
module slice(side){
 if(side==undef) children();
 else intersection(){children();clip(side);}
}
// Component side, row 1 at rear. Last group is an unpopulated keep-out.
function gx(c)=PERFBOARD_X+(PERFBOARD_W-29*2.54)/2+(c-1)*2.54;
function gy(r)=PERFBOARD_Y+(PERFBOARD_L+23*2.54)/2-(r-1)*2.54;
BOARD_PLUG_H=16.5;
groups=[[2,12,18],[19,13,15],[16,29,30],[16,20,23]];
module hardware(side=undef){
 for(g=groups){
  empty=g[1]==20;
  color(empty?"Goldenrod":"#64308a") slice(side)
   rect(gx((g[1]+g[2])/2),gy(g[0]),P,3+2.54*(g[2]-g[1]),3,empty?.1:BOARD_PLUG_H);
 }

 color([.06,.55,.29,.65]) slice(side) translate([PERFBOARD_X,PERFBOARD_Y,B]) cube([PERFBOARD_W,PERFBOARD_L,PERFBOARD_THICKNESS]);
 color("MidnightBlue") for(r=[8,15]) slice(side) rect(gx(8.5),gy(r),P,40.64,2.54,HEADER_STACK_H);
 color([.1,.35,.9,.85]) slice(side) translate([DX,DABAO_Y,D]) cube([41,21,1.6]);
 color("Silver") slice(side) translate([DX-1.185,UY-4.47,UZ-1.58]) cube([6,8.94,3.16]);
 color([.06,.42,.45,.85]) slice(side) rect(OLED_CX,OLED_CY,O-OLED_T,OLED_W,OLED_L,OLED_T);
 color("#24344a") slice(side) rect(OLED_CX,OLED_CY+GLASS_DY,O,62,40,GLASS_H);
 color("#ffbe57") slice(side) rect(OLED_CX,OLED_CY+GLASS_DY,O+GLASS_H,55,27.5,.05);
 hy=OLED_CY+OLED_L/2-3;
 color([1,.45,.08,.42]) slice(side) rect(OLED_CX,hy,O,52,5,DUPONT_H);
 for(i=[0:19]) color("Gold") slice(side) rod(OLED_CX+(i-9.5)*2.54,hy,O,1,7);
 for(i=[0,1,3,6,7,14,15]) color("#392855") slice(side) rect(OLED_CX+(i-9.5)*2.54,hy,O+2,2.4,2.5,12);
 for(x=keys){
  color("DimGray") slice(side) rect(x,OK_CY,P,12,12,BUTTON_H-1.5);
  color("Gold") slice(side) rod(x,OK_CY,K-1.5,6,1.5);
  color(x==OK_CX?"#19c497":"#ff8059") slice(side) translate([x,OK_CY,K]) key(x==OK_CX);
 }
 color([.28,.19,.56,.8]) slice(side) rect(ENCODER_CX,ENCODER_CY,H-ENCODER_DEPTH,16,16,ENCODER_DEPTH);
 color("#222936") slice(side) rod(ENCODER_CX,ENCODER_CY,H+LID_T,15,14);
 color([.09,.29,.8,.82]) slice(side) rect(TOGGLE_CX,TOGGLE_CY,H-TOGGLE_DEPTH,14,12,TOGGLE_DEPTH);
 color("Crimson") slice(side) rod(TOGGLE_CX,TOGGLE_CY,H+LID_T,9,16);
 color("#363744") slice(side) rod(PIEZO_CX,PIEZO_CY,P,12,PIEZO_H);
}
module scene(xray=false){
 hardware();
 color([.46,.56,.65,xray?.24:.42]) base();
 color([.78,.85,.9,xray?.16:.26]) translate([0,0,H]) lid();
}
// Offset section looking from -X. Jog at Y=41 to pass through Dabao, then back at 84.
module clip(side){
 if(side) union(){
  translate([OK_CX,-1,-1]) cube([1,42,100]);
  translate([ENCODER_CX,41,-1]) cube([1,43,100]);
  translate([OK_CX,84,-1]) cube([1,130,100]);
 } else translate([-1,OK_CY,-1]) cube([200,200,100]);
}
module section(side){
 color("#849aaa") intersection(){base();clip(side);}
 color("#bcc9d5") intersection(){translate([0,0,H]) lid();clip(side);}
 hardware(side);
}
if(PART=="base") base();
else if(PART=="lid") lid();
else if(PART=="plunger_allow") key(true);
else if(PART=="plunger_deny") key(false);
else if(PART=="desk_stand") stand();
else if(PART=="assembly") hero();
else if(PART=="top") face();
else if(PART=="inside") color("#c7bbaa") lid();
else if(PART=="collision") collision();
else if(PART=="wafer") lid(true);
else if(PART=="coupon") difference(){
 linear_extrude(LID_T) translate([3,3]) offset(r=3) square([54,14]);
 apertures([10,10],[30,10],[[50,10]],LID_T);
}
else if(PART=="xray") scene(PART=="xray");
else if(PART=="section_x" || PART=="section_y") section(PART=="section_x");
else assert(false,"Unknown PART");
