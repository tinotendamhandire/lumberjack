"""Shared dimensions for the axe-controller prototype (mm).

Chassis frame: X across (0 = outer face of the left side, player's left), Z front-to-back
(0 = front face of the side panels), Y up from the top of the MDF base.
Top-plate frame: x_in across the 500mm inner width (0 = inside face of the left side),
s along the sloped top surface from its front edge.
Everything marked TBC is a datasheet guess to check with the real part before cutting metal.
"""
import math

# ---- chassis
THETA = 8.0                     # top slope, degrees
TAN = math.tan(math.radians(THETA))
COS = math.cos(math.radians(THETA))
T_AL = 2.0                      # aluminium sheet (5052-H32 bends cleanly)
T_SIDE = 15.0                   # printed side thickness
W_IN = 500.0                    # inside width between the sides
W = W_IN + 2 * T_SIDE           # 530 overall
TOP_LEN = 293.0                 # sloped top: 258 switch/display area + 35 knob strip
D = TOP_LEN * COS - 2 * T_AL    # side panel depth (horizontal)
H_F = 45.0                      # side height at the front
H_B = H_F + D * TAN             # side height at the back
T_MDF = 12.0
REAR_FLANGE = 15.0              # top sheet's flange down over the rear panel
BASE_FLANGE = 125.0             # rear bracket's flange along the MDF (carries the PCB)
STANDOFF = 8.0                  # PCB standoff height above the bracket flange
PCB_T = 1.6
BEND_R = T_AL                   # inside bend radius
K = 0.33                        # K-factor for 5052, air bend

def underside(z):
    """Height of the top sheet's underside above the MDF at depth z."""
    return H_F + z * TAN

# ---- top plate layout (x_in, s)
SW_COLS = [40 + 70 * i for i in range(7)]
ROWS_S = {1: 157.0, 2: 96.0, 3: 35.0}          # row 1 (effects, tuner needle) is at the back
LED_DS = 24.0                                   # LED sits this far behind its switch
LOOPER = [(260.0, 222.0), (330.0, 222.0), (400.0, 222.0), (470.0, 222.0)]
KNOBS = [(290.0, 276.0), (340.0, 276.0), (390.0, 276.0), (440.0, 276.0)]
LCD_MODULE = (15.0, 190.0, 180.0, 65.0)        # x_in, s, w, h of the 240x64 module
LCD_WINDOW = (138.0, 44.0)                     # view area 133x39 + margin, centred on the module (TBC)
LCD_FRAME_HOLES = [(8.0, 183.0), (202.0, 183.0), (8.0, 262.0), (202.0, 262.0)]  # printed clamp frame

HOLE_SW = 12.0          # footswitch bushing (confirmed 8 Nov)
HOLE_LED = 6.5          # 5mm chrome bezel (confirmed 8 Nov)
HOLE_KNOB = 7.5         # encoder bushing (confirmed 8 Nov)
HOLE_M3 = 3.4
HOLE_RIVNUT_M3 = 5.0
TOP_SCREW_S = [25.0, 105.0, 185.0, 265.0]

def switches():
    out = []
    for r in (1, 2, 3):
        for i, x in enumerate(SW_COLS):
            out.append((f"SW{(r - 1) * 7 + i + 1}", x, ROWS_S[r]))
    for i, (x, s) in enumerate(LOOPER):
        out.append((["REC", "PLAY", "DUB", "UNDO"][i], x, s))
    return out

# ---- ribs (front-to-back stiffeners between switch columns)
RIB_X_IN = [145.0, 355.0]
RIB_Z = (10.0, 175.0)

# ---- rear board: jacks along its back edge, in order across (x_in of each jack's centre)
# front: which local direction the mating face points; front_off: local coordinate of the
# face that sits against the panel; h: socket centre height above the PCB top (TBC unless datasheet)
JACK_TYPES = {
    "DC":   dict(fp="Connector_BarrelJack:BarrelJack_Horizontal", width=9.0,   # generic DC-005 (slotted pins)
                 front=(-1, 0), front_off=-13.7, h=6.5, hole=("round", 11.0), axis_off=0.0),
    "USB":  dict(fp="Connector_USB:USB_B_OST_USB-B1HSxx_Horizontal", width=12.1,
                 front=(1, 0), front_off=15.01, h=5.5, hole=("rect", 13.5, 12.5), axis_off=1.25),
    "DIN":  dict(fp="axe-controller:DIN-5_CUI_SDS-50J_Horizontal", width=20.0,
                 front=(0, -1), front_off=0.0, h=9.7, hole=("round", 16.5), axis_off=0.0),
    "TRS":  dict(fp="Connector_Audio:Jack_6.35mm_Neutrik_NMJ6HFD2_Horizontal", width=18.2,
                 front=(-1, 0), front_off=-3.95, h=8.1, hole=("round", 10.0), axis_off=8.115),
}
JACK_ROW = [("DC", "DC"), ("USB", "USB"), ("MIDI OUT", "DIN"), ("MIDI IN", "DIN"), ("MIDI THRU", "DIN"),
            ("EXP 1", "TRS"), ("EXP 2", "TRS"), ("AUX 3", "TRS"), ("AUX 4", "TRS")]
JACK_GAP = 4.0
PCB_X0 = 4.0            # x_in of the board's left edge
PCB_MARGIN = 9.0        # clear strip at each side for the M3 standoffs
PCB_EDGE_GAP = 0.5      # board's rear edge sits this far in front of the panel's inner face

def jack_positions():
    """x_in of each jack's centre, packed left to right."""
    x = PCB_X0 + PCB_MARGIN
    out = []
    for label, kind in JACK_ROW:
        w = JACK_TYPES[kind]["width"]
        out.append((label, kind, x + w / 2))
        x += w + JACK_GAP
    return out

def jack_hole_height(kind):
    return T_AL + STANDOFF + PCB_T + JACK_TYPES[kind]["h"]

PCB_D = 110.0           # board depth, rear edge to front edge
# EtherCON feedthrough (Neutrik NE8FDP, D-size) on the rear panel, patched to the board's RJ45.
# Position is x_in of its centre and height above the MDF. Cutout per Neutrik D-series: 24 round,
# two 3.2 holes on a 19 x 24 diagonal (TBC against the part).
ETHERCON = dict(x_in=232.0, y=45.0, d=24.0, hole=3.2, dx=9.5, dy=12.0)
