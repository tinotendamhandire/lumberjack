"""Generate the axe-controller main board schematic (KiCad 7 format, opens in KiCad 10).

Every pin connects through a named net label, so the netlist is explicit and the
board can be laid out straight from it. Run: python3 gen.py <outdir>
"""
import sys, uuid, re, collections
import libread

PROJECT = "axe-controller"
ROOT = str(uuid.uuid5(uuid.NAMESPACE_URL, "axe-controller/root"))
_n = 0
def uid():
    global _n; _n += 1
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"axe-controller/{_n}"))

# ---------------------------------------------------------------- footprints
FP = dict(
    R="Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P7.62mm_Horizontal",
    C="Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P5.00mm",
    CP8="Capacitor_THT:CP_Radial_D8.0mm_P3.50mm",
    CP10="Capacitor_THT:CP_Radial_D10.0mm_P5.00mm",
    D41="Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal",
    D201="Diode_THT:D_DO-201AD_P12.70mm_Horizontal",
    D35="Diode_THT:D_DO-35_SOD27_P7.62mm_Horizontal",
    DIP28="Package_DIP:DIP-28_W7.62mm_Socket",
    DIP20="Package_DIP:DIP-20_W7.62mm_Socket",
    DIP8="Package_DIP:DIP-8_W7.62mm_Socket",
    SOT23="Package_TO_SOT_SMD:SOT-23",
    TRIM="Potentiometer_THT:Potentiometer_Bourns_3296W_Vertical",
    SJ3="Jumper:SolderJumper-3_P1.3mm_Open_RoundedPad1.0x1.5mm",
    SIP9="Resistor_THT:R_Array_SIP9",
    SOCK22="Connector_PinSocket_2.54mm:PinSocket_1x22_P2.54mm_Vertical",
    HDR20="Connector_PinHeader_2.54mm:PinHeader_1x20_P2.54mm_Vertical",
    HDR4="Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical",
    XH8="Connector_JST:JST_XH_B8B-XH-A_1x08_P2.50mm_Vertical",
    XH5="Connector_JST:JST_XH_B5B-XH-A_1x05_P2.50mm_Vertical",
    XH3="Connector_JST:JST_XH_B3B-XH-A_1x03_P2.50mm_Vertical",
    XH2="Connector_JST:JST_XH_B2B-XH-A_1x02_P2.50mm_Vertical",
    PTC="Fuse:Fuse_Bourns_MF-RHT100",
    DC="Connector_BarrelJack:BarrelJack_Horizontal",
    USBB="Connector_USB:USB_B_OST_USB-B1HSxx_Horizontal",
    DIN="axe-controller:DIN-5_CUI_SDS-50J_Horizontal",
    TRS="Connector_Audio:Jack_6.35mm_Neutrik_NMJ6HFD2_Horizontal",
    IDC20="Connector_IDC:IDC-Header_2x10_P2.54mm_Vertical",
    RJ45="Connector_RJ:RJ45_Amphenol_RJHSE5380",
    HDR6="Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical",
    HDR10="Connector_PinHeader_2.54mm:PinHeader_1x10_P2.54mm_Vertical",
    WIRE4="Connector_Wire:SolderWire-0.5sqmm_1x04_P4.6mm_D0.9mm_OD2.1mm",
    NONE="",
)

# ---------------------------------------------------------------- parts
# Each part: (block, ref prefix, lib_id, value, footprint, {pin number: net or None for no-connect})
parts = []
def P(block, prefix, lib, value, fp, pins, note=None):
    parts.append(dict(block=block, prefix=prefix, lib=lib, value=value, fp=FP[fp], pins=pins, note=note, fpkey=fp))

NC = None

# --- ESP32-S3 DevKitC-1 (N16R8) as two 22-pin sockets. Pinout = Espressif DevKitC-1;
#     check against the silkscreen of the clone board before ordering PCBs.
J1 = {1:"+3V3",2:"+3V3",3:"ESP_EN",4:"LCD_D0",5:"LCD_D1",6:"LCD_D2",7:"LCD_D3",8:"SDA",9:"SCL",
      10:"MIDI_TX",11:"MIDI_RX",12:"LCD_D4",13:"MCP_INT",14:NC,15:"LCD_D5",16:"LCD_D6",
      17:"LCD_D7",18:"LCD_WR_3V",19:"LCD_CD_3V",20:"LED_DATA_3V",21:"+5V",22:"GND"}
J2 = {1:"GND",2:"ESP_TX",3:"ESP_RX",4:"EXP1",5:"EXP2",6:"ENC3_B",7:"ENC3_A",8:"ENC2_B",9:"ENC2_A",
      10:"ENC1_B",11:NC,12:NC,13:NC,14:"ESP_IO0",15:NC,16:"ENC4_B",17:"ENC4_A",18:"ENC1_A",
      19:"USB_DP",20:"USB_DM",21:"GND",22:"GND"}
P("ESP32-S3 DEVKITC-1", "J", "Connector_Generic:Conn_01x22", "DevKitC-1 left (J1)", "SOCK22", J1)
P("ESP32-S3 DEVKITC-1", "J", "Connector_Generic:Conn_01x22", "DevKitC-1 right (J3)", "SOCK22", J2)
P("ESP32-S3 DEVKITC-1", "J", "Connector_Generic:Conn_01x06", "DEBUG (3V3 GND EN IO0 TX RX)", "HDR6",
  {1:"+3V3", 2:"GND", 3:"ESP_EN", 4:"ESP_IO0", 5:"ESP_TX", 6:"ESP_RX"})

# --- Power: ONE input, 9-18V DC centre-negative (barrel pin 1 = centre = GND), one 5V rail
P("POWER", "J", "Connector:Barrel_Jack_Switch", "DC in 9-18V (centre -) DC-005", "DC", {1:"GND", 2:"PWR_JACK", 3:NC})
# Two inputs on one rail: the DC jack OR power over the snake (RJ45 1+7 / 2+8), each through its own Schottky,
# then one polyfuse (1.0 A hold keeps the Cat5e's two +V conductors safe), then the buck.
P("POWER", "D", "Device:D_Schottky", "1N5822 (DC jack)", "D201", {2:"PWR_JACK", 1:"PWR_OR"})
P("POWER", "D", "Device:D_Schottky", "1N5822 (snake)", "D201", {2:"PWR_SNAKE", 1:"PWR_OR"})
P("POWER", "F", "Device:Polyfuse", "1.0A hold MF-RHT100", "PTC", {1:"PWR_OR", 2:"+9V"})
P("POWER", "C", "Device:C_Polarized", "100u 25V", "CP8", {1:"+9V", 2:"GND"})
P("POWER", "J", "Connector_Generic:Conn_01x04", "Buck module on wires (IN+ GND OUT+ GND)", "WIRE4",
  {1:"+9V", 2:"GND", 3:"+5V", 4:"GND"})
P("POWER", "C", "Device:C_Polarized", "470u 16V", "CP8", {1:"+5V", 2:"GND"})
P("POWER", "#FLG", "power:PWR_FLAG", "PWR_FLAG", "NONE", {1:"GND"})
P("POWER", "#FLG", "power:PWR_FLAG", "PWR_FLAG", "NONE", {1:"+3V3"})
P("POWER", "#FLG", "power:PWR_FLAG", "PWR_FLAG", "NONE", {1:"+5V"})

# --- MIDI (same as the sniffer)
P("MIDI", "J", "Connector:DIN-5_180degree", "MIDI OUT (SDS-50J)", "DIN", {1:NC, 2:"GND", 3:NC, 4:"MIDI_OUT_4", 5:"MIDI_OUT_5"})
P("MIDI", "R", "Device:R", "33", "R", {1:"+3V3", 2:"MIDI_OUT_4"})
P("MIDI", "R", "Device:R", "10", "R", {1:"MIDI_TX", 2:"MIDI_OUT_5"})
P("MIDI", "J", "Connector:DIN-5_180degree", "MIDI IN (SDS-50J)", "DIN", {1:NC, 2:NC, 3:NC, 4:"MIDI_IN_4", 5:"MIDI_IN_5"})
P("MIDI", "R", "Device:R", "220", "R", {1:"MIDI_IN_4", 2:"OPTO_A"})
P("MIDI", "D", "Device:D", "1N4148", "D35", {1:"OPTO_A", 2:"MIDI_IN_5"})
P("MIDI", "U", "Isolator:6N138", "6N138", "DIP8", {2:"OPTO_A", 3:"MIDI_IN_5", 5:"GND", 6:"MIDI_RX", 7:"OPTO_B", 8:"+5V"}, note="ic:opto")
P("MIDI", "R", "Device:R", "1k", "R", {1:"+3V3", 2:"MIDI_RX"})
P("MIDI", "C", "Device:C", "100n", "C", {1:"+5V", 2:"GND"}, note="dec:opto")
P("MIDI", "R", "Device:R", "4.7k", "R", {1:"OPTO_B", 2:"GND"})
# hardware THRU: buffered copy of MIDI IN through a spare 74HCT245 channel, classic 5V output
P("MIDI", "J", "Connector:DIN-5_180degree", "MIDI THRU (SDS-50J)", "DIN", {1:NC, 2:"GND", 3:NC, 4:"MIDI_THRU_4", 5:"MIDI_THRU_5"})
P("MIDI", "R", "Device:R", "220", "R", {1:"+5V", 2:"MIDI_THRU_4"})
P("MIDI", "R", "Device:R", "220", "R", {1:"MIDI_THRU_BUF", 2:"MIDI_THRU_5"})
# snake: RJ45 on the board, patched to an EtherCON feedthrough (NE8FDP) on the rear panel.
# Pinout as in docs/HARDWARE.md: 1+7 = +V in, 2+8 = GND, 3/6 = MIDI in (parallel with the DIN), 4/5 = MIDI out.
P("MIDI", "J", "Connector_Generic_Shielded:Conn_01x08_Shielded", "SNAKE RJ45 (to EtherCON)", "RJ45",
  {1:"PWR_SNAKE", 7:"PWR_SNAKE", 2:"GND", 8:"GND", 3:"MIDI_IN_4", 6:"MIDI_IN_5", 4:"SNAKE_OUT_4", 5:"SNAKE_OUT_5", "SH":"GND"})
P("MIDI", "R", "Device:R", "33", "R", {1:"+3V3", 2:"SNAKE_OUT_4"})
P("MIDI", "R", "Device:R", "10", "R", {1:"MIDI_TX", 2:"SNAKE_OUT_5"})

# --- Level shifters (74HCT245 on +5V, DIR high = A->B, /OE low)
d = {1:"+5V", 19:"GND", 20:"+5V", 10:"GND"}
for i in range(8):
    d[2+i] = f"LCD_D{i}"; d[18-i] = f"LCD_DB{i}"
P("LEVEL SHIFT", "U", "74xx:74LS245", "74HCT245 (data)", "DIP20", d, note="ic:hct_data")
d = {1:"+5V", 19:"GND", 20:"+5V", 10:"GND",
     2:"LCD_WR_3V", 18:"LCD_WR", 3:"LCD_CD_3V", 17:"LCD_CD", 4:"LCD_RST_3V", 16:"LCD_RST",
     5:"LED_DATA_3V", 15:"LED_DATA_5V", 6:"MIDI_RX", 7:"GND", 8:"GND", 9:"GND", 14:"MIDI_THRU_BUF", 13:NC, 12:NC, 11:NC}
P("LEVEL SHIFT", "U", "74xx:74LS245", "74HCT245 (control)", "DIP20", d, note="ic:hct_ctl")
P("LEVEL SHIFT", "C", "Device:C", "100n", "C", {1:"+5V", 2:"GND"}, note="dec:hct_data")
P("LEVEL SHIFT", "C", "Device:C", "100n", "C", {1:"+5V", 2:"GND"}, note="dec:hct_ctl")
# defined levels while the S3 and the expander pins are still floating at power-up
P("LEVEL SHIFT", "R", "Device:R", "10k", "R", {1:"LCD_RST_3V", 2:"GND"})
P("LEVEL SHIFT", "R", "Device:R", "10k", "R", {1:"+3V3", 2:"LCD_WR_3V"})
P("LEVEL SHIFT", "R", "Device:R", "10k", "R", {1:"LED_DATA_3V", 2:"GND"})

# --- LCD 240x64 T6963C (write-only bus)
d = {1:"GND", 2:"GND", 3:"+5V", 4:"LCD_V0", 5:"LCD_WR", 6:"LCD_RD", 7:"GND", 8:"LCD_CD",
     9:"LCD_VEE", 10:"LCD_RST", 19:"LCD_FS", 20:NC}
for i in range(8): d[11+i] = f"LCD_DB{i}"
P("LCD", "J", "Connector_Generic:Conn_02x10_Odd_Even", "LCD 240x64 ribbon (wire n = LCD pin n)", "IDC20", d)
P("LCD", "R", "Device:R", "10k", "R", {1:"+5V", 2:"LCD_RD"})
P("LCD", "RV", "Device:R_Potentiometer_Trim", "20k contrast", "TRIM", {1:"+5V", 2:"LCD_V0", 3:"LCD_VEE"})
P("LCD", "JP", "Jumper:SolderJumper_3_Open", "FS: solder 1-2 (GND, 8x8 font)", "SJ3", {1:"GND", 2:"LCD_FS", 3:"+5V"})
P("LCD", "J", "Connector_Generic:Conn_01x02", "LCD backlight (A, K)", "XH2", {1:"LCD_LEDA", 2:"LCD_LEDK"})
P("LCD", "R", "Device:R", "TBD (measure BL current)", "R", {1:"+5V", 2:"LCD_LEDA"})
P("LCD", "Q", "Transistor_FET:BSS138", "AO3400A", "SOT23", {1:"BL_EN", 2:"GND", 3:"LCD_LEDK"})
P("LCD", "R", "Device:R", "100k", "R", {1:"BL_EN", 2:"GND"})
P("LCD", "C", "Device:C", "100n", "C", {1:"+5V", 2:"GND"}, note="lcd")

# --- Footswitch LEDs (PL9823 chain on row boards)
P("LEDS", "R", "Device:R", "330", "R", {1:"LED_DATA_5V", 2:"LED_DIN"})
P("LEDS", "J", "Connector_Generic:Conn_01x03", "LED chain (5V, DIN, GND)", "XH3", {1:"+5V", 2:"LED_DIN", 3:"GND"})
P("LEDS", "C", "Device:C_Polarized", "1000u 10V", "CP10", {1:"+5V", 2:"GND"})

# --- MCP23017 x3 (GPA7/GPB7 are output-only on current parts)
def mcp(addr_bits, gpa, gpb, value):
    d = {9:"+3V3", 10:"GND", 12:"SCL", 13:"SDA", 18:"+3V3", 19:"MCP_INT", 20:"MCP_INT"}
    for i, a in enumerate(addr_bits): d[15+i] = "+3V3" if a else "GND"
    for i in range(8): d[21+i] = gpa[i]; d[1+i] = gpb[i]
    P("INPUTS", "U", "Interface_Expansion:MCP23017_SP", value, "DIP28", d, note="ic:"+value)
    P("INPUTS", "C", "Device:C", "100n", "C", {1:"+3V3", 2:"GND"}, note="dec:"+value)
SW = [f"SW{i}" for i in range(1, 22)]
mcp((0,0,0), SW[0:7]+["LCD_RST_3V"], SW[7:14]+["BL_EN"], "MCP23017 @0x20")
mcp((1,0,0), SW[14:21]+[NC], ["LOOP_REC","LOOP_PLAY","LOOP_DUB","LOOP_UNDO",NC,NC,NC,NC], "MCP23017 @0x21")
mcp((0,1,0), ["ENC1_SW","ENC2_SW","ENC3_SW","ENC4_SW","SPARE_A4","SPARE_A5","SPARE_A6","SPARE_A7"], ["AUX3_T","AUX3_R","AUX4_T","AUX4_R","SPARE_B4","SPARE_B5","SPARE_B6","SPARE_B7"], "MCP23017 @0x22")
P("INPUTS", "R", "Device:R", "4.7k", "R", {1:"+3V3", 2:"SDA"})
P("INPUTS", "R", "Device:R", "4.7k", "R", {1:"+3V3", 2:"SCL"})
P("INPUTS", "R", "Device:R", "10k", "R", {1:"+3V3", 2:"MCP_INT"})
# pull-ups: bussed 8x10k networks, common pin 1 to 3V3
pulled = SW + ["LOOP_REC","LOOP_PLAY","LOOP_DUB","LOOP_UNDO","ENC1_SW","ENC2_SW","ENC3_SW","ENC4_SW","AUX3_T","AUX3_R","AUX4_T"]
for k in range(4):
    d = {1:"+3V3"}
    for i in range(8): d[2+i] = pulled[k*8+i]
    P("INPUTS", "RN", "Device:R_Network08", "8x10k bussed", "SIP9", d)
P("INPUTS", "R", "Device:R", "10k", "R", {1:"+3V3", 2:"AUX4_R"})
P("INPUTS", "J", "Connector_Generic:Conn_01x10", "SPARE IO 0x22 (3V3 GND A4 A5 A6 A7out B4 B5 B6 B7out)", "HDR10",
  {1:"+3V3", 2:"GND", 3:"SPARE_A4", 4:"SPARE_A5", 5:"SPARE_A6", 6:"SPARE_A7", 7:"SPARE_B4", 8:"SPARE_B5", 9:"SPARE_B6", 10:"SPARE_B7"})
P("INPUTS", "J", "Connector_Generic:Conn_01x05", "I2C expansion (5V 3V3 GND SDA SCL)", "XH5",
  {1:"+5V", 2:"+3V3", 3:"GND", 4:"SDA", 5:"SCL"})

# --- Switch connectors
for r, sl in enumerate([SW[0:7], SW[7:14], SW[14:21]], 1):
    d = {i+1: s for i, s in enumerate(sl)}; d[8] = "GND"
    P("SWITCHES", "J", "Connector_Generic:Conn_01x08", f"Row {r} switches", "XH8", d)
P("SWITCHES", "J", "Connector_Generic:Conn_01x05", "Looper switches", "XH5",
  {1:"LOOP_REC", 2:"LOOP_PLAY", 3:"LOOP_DUB", 4:"LOOP_UNDO", 5:"GND"})

# --- GAIN knobs (pinout of the S4 knob board TBD)
enc_lines = []
for n in range(1, 5):
    P("KNOBS", "J", "Connector_Generic:Conn_01x05", f"GAIN knob {n} (A C B SW SWC)", "XH5",
      {1:f"ENC{n}_A", 2:"GND", 3:f"ENC{n}_B", 4:f"ENC{n}_SW", 5:"GND"})
    enc_lines += [f"ENC{n}_A", f"ENC{n}_B"]
d = {1:"+3V3"}
for i, s in enumerate(enc_lines): d[2+i] = s
P("KNOBS", "RN", "Device:R_Network08", "8x10k bussed", "SIP9", d)
for s in enc_lines:
    P("KNOBS", "C", "Device:C", "10n", "C", {1:s, 2:"GND"})

# --- Expression + aux jacks (reused S4 TRS jacks)
for n in (1, 2):
    P("PEDALS", "J", "Connector_Audio:AudioJack3", f"EXP {n} (NMJ6HFD2)", "TRS", {"T":f"EXP{n}_T", "R":f"EXP{n}_R", "S":"GND"})
    P("PEDALS", "R", "Device:R", "220", "R", {1:"+3V3", 2:f"EXP{n}_R"})
    P("PEDALS", "R", "Device:R", "1k", "R", {1:f"EXP{n}_T", 2:f"EXP{n}"})
    P("PEDALS", "C", "Device:C", "100n", "C", {1:f"EXP{n}", 2:"GND"})
    P("PEDALS", "R", "Device:R", "100k", "R", {1:f"EXP{n}", 2:"GND"})
for n in (3, 4):
    P("PEDALS", "J", "Connector_Audio:AudioJack3", f"AUX {n} (NMJ6HFD2)", "TRS", {"T":f"AUX{n}_T", "R":f"AUX{n}_R", "S":"GND"})

# --- USB (VBUS left open so a laptop can't back-feed rail A)
P("USB", "J", "Connector:USB_B", "USB-B (rear) USB-B1HSxx", "USBB", {1:NC, 2:"USB_DM", 3:"USB_DP", 4:"GND", 5:"GND"})

# ---------------------------------------------------------------- checks
nets = collections.defaultdict(list)
for p in parts:
    libpins = {lp["num"]: lp for lp in libread.pins(p["lib"]) if not lp["hidden"]}
    given = {str(k): v for k, v in p["pins"].items()}
    missing = set(libpins) - set(given)
    extra = set(given) - set(libpins)
    assert not extra, (p["value"], extra)
    assert not missing, (p["value"], sorted(missing))
    p["given"] = given; p["libpins"] = libpins
    for k, v in given.items():
        if v: nets[v].append((p["value"], k))
lonely = {n: c for n, c in nets.items() if len(c) < 2}
assert not lonely, lonely

# ---------------------------------------------------------------- references
counters = collections.Counter()
for p in parts:
    counters[p["prefix"]] += 1
    p["ref"] = f'{p["prefix"]}{counters[p["prefix"]]}' if p["prefix"] != "#FLG" else f'#FLG0{counters[p["prefix"]]}'

# ---------------------------------------------------------------- layout
G = 2.54
def snap(v): return round(v / G) * G
CH = 1.05  # mm per label character, font 1.27
def extents(p):
    xs = []; ys = []
    lpad = {0: 0, 90: 0, 180: 0, 270: 0}
    for num, lp in p["libpins"].items():
        net = p["given"][num]
        L = (len(net) * CH + 2) if net else 2
        xs.append(lp["x"]); ys.append(lp["y"])
        lpad[lp["a"]] = max(lpad[lp["a"]], L)
    # pin angle 0 -> label to the left; 180 -> right; 90 -> below; 270 -> above
    b = libread.get(p["lib"])
    for m in re.finditer(r'\((?:start|end|xy|center) ([-\d.]+) ([-\d.]+)\)', b):
        xs.append(float(m.group(1))); ys.append(float(m.group(2)))
    x0 = min(xs) - lpad[0] - 2; x1 = max(xs) + lpad[180] + 2
    y0 = min(ys) - lpad[90] - 2; y1 = max(ys) + lpad[270] + 2   # lib coords, y up
    return x0, x1, y0, y1

ROWS = [
    [("ESP32-S3 DEVKITC-1", 20, 105), ("LEVEL SHIFT", 135, 150), ("LCD", 300, 275)],
    [("INPUTS", 20, 555)],
    [("POWER", 20, 150), ("MIDI", 180, 315), ("LEDS", 505, 80)],
    [("SWITCHES", 20, 120), ("KNOBS", 150, 175), ("PEDALS", 335, 125), ("USB", 470, 40)],
]
placed = []
texts = []
bottoms = {}
ytop = 22
for row in ROWS:
    rowbottom = ytop
    for name, ox, width in row:
        oy = ytop
        texts.append((name, ox, oy))
        x = ox; y = oy + 6; rowh = 0
        for p in [q for q in parts if q["block"] == name]:
            x0, x1, y0, y1 = extents(p)
            HEAD = 6.5   # strip for reference + value above the labels
            textw = max(len(p["value"]), len(p["ref"])) * 1.05 + 2
            w = max(x1 - x0, textw); h = y1 - y0 + HEAD
            if x + w > ox + width and x > ox:
                x = ox; y += rowh + 4; rowh = 0
            p["at"] = (snap(x - x0), snap(y + HEAD + y1))
            p["bbox"] = (x, y, x + w, y + h)
            x += w + 3; rowh = max(rowh, h)
        bottoms[name] = y + rowh
        rowbottom = max(rowbottom, y + rowh)
    ytop = rowbottom + 14

# ---------------------------------------------------------------- write
def q(s): return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'
def eff(hide=False, size=1.27, justify=None):
    j = f" (justify {justify})" if justify else ""
    return f"(effects (font (size {size} {size})){j}{' hide' if hide else ''})"

out = []
out.append(f'(kicad_sch (version 20230121) (generator eeschema)\n  (uuid {ROOT})\n  (paper "A1")')
out.append('  (title_block (title "Axe-FX II foot controller - main board") (date "2026-11-24") (rev "0.22")'
           ' (comment 1 "Generated from the parts list doc. Every connection is a named net label.")'
           ' (comment 2 "Check DevKitC-1 pinout, LCD pin 1 end and S4 knob board pinout against real parts."))')
libs = []
seen = set()
for p in parts:
    if p["lib"] in seen: continue
    seen.add(p["lib"])
    b = libread.get(p["lib"])
    name = p["lib"].split(":")[1]
    b = b.replace(f'(symbol "{name}"', f'(symbol "{p["lib"]}"', 1)
    libs.append(b)
out.append("  (lib_symbols\n" + "\n".join(libs) + "\n  )")

LABEL_ANG = {0: 180, 180: 0, 90: 270, 270: 90}
for p in parts:
    ax, ay = p["at"]
    x0, y0, x1, y1 = p["bbox"]
    is_flag = p["prefix"] == "#FLG"
    props = [
        ("Reference", p["ref"], (x0, y0 + 2.5), is_flag),
        ("Value", p["value"], (x0, y0 + 5), is_flag),
        ("Footprint", p["fp"], (ax, ay), True),
        ("Datasheet", "~", (ax, ay), True),
    ]
    p["uuid"] = uid()
    s = [f'  (symbol (lib_id {q(p["lib"])}) (at {ax:.2f} {ay:.2f} 0) (unit 1)',
         f'    (in_bom {"no" if is_flag else "yes"}) (on_board {"no" if is_flag else "yes"}) (dnp no)',
         f'    (uuid {p["uuid"]})']
    for k, v, (px, py), hide in props:
        s.append(f'    (property {q(k)} {q(v)} (at {px:.2f} {py:.2f} 0) {eff(hide, justify="left")})')
    for num in p["libpins"]:
        s.append(f'    (pin {q(num)} (uuid {uid()}))')
    s.append(f'    (instances (project {q(PROJECT)} (path "/{ROOT}" (reference {q(p["ref"])}) (unit 1))))')
    s.append('  )')
    out.append("\n".join(s))
    for num, lp in p["libpins"].items():
        net = p["given"][num]
        px = round(ax + lp["x"], 2); py = round(ay - lp["y"], 2)
        if net is None:
            out.append(f'  (no_connect (at {px:.2f} {py:.2f}) (uuid {uid()}))')
        else:
            la = LABEL_ANG[lp["a"]]
            just = "left bottom" if la in (0, 90) else "right bottom"
            out.append(f'  (label {q(net)} (at {px:.2f} {py:.2f} {la}) (fields_autoplaced) {eff(justify=just)} (uuid {uid()}))')

for name, x, y in texts:
    out.append(f'  (text {q(name)} (at {x:.2f} {y:.2f} 0) (effects (font (size 2.54 2.54) (thickness 0.508) bold) (justify left bottom)) (uuid {uid()}))')
notes = [
    ("All pins of the DevKitC-1 clone must be checked against its silkscreen before the PCB is ordered.", 20, ytop),
    ("LCD bus is write-only: /RD high, /CE low, firmware uses fixed delays. One 5V rail from one DC input (9-18V, centre negative).", 20, ytop + 4),
    ("Switch inputs: 10k bussed networks to 3V3, switch to GND, debounce in firmware. GPA7/GPB7 are outputs only.", 20, ytop + 8),
]
for t, x, y in notes:
    out.append(f'  (text {q(t)} (at {x:.2f} {y:.2f} 0) {eff(justify="left bottom")} (uuid {uid()}))')

out.append(f'  (sheet_instances (path "/" (page "1")))\n)')

outdir = sys.argv[1]
open(f"{outdir}/{PROJECT}.kicad_sch", "w").write("\n".join(out) + "\n")
print(f"{len(parts)} symbols, {len(nets)} nets")
for name in bottoms: print(f"  {name:20s} bottom y = {bottoms[name]:.0f}")

import json
want = collections.defaultdict(list)
for p in parts:
    for k, v in p["given"].items():
        if v: want[v].append([p["ref"], k])
json.dump(want, open(f"{outdir}/intended_nets.json", "w"), indent=0)

json.dump([dict(ref=p["ref"], value=p["value"], fp=p["fp"], uuid=p["uuid"], block=p["block"], tag=p["note"], fpkey=p["fpkey"],
                pins={k: v for k, v in p["given"].items()}) for p in parts if not p["ref"].startswith("#")],
          open(f"{outdir}/parts.json", "w"), indent=1)
