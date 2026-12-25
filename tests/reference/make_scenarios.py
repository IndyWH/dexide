"""Writes the scenario files used to compare Dexide with the original Dexed.

usage: make_scenarios.py BANK_FOLDER OUTPUT_FOLDER [RANDOM_SCENARIOS]
"""
import os
import random
import sys

banks, out = (os.path.abspath(a) for a in sys.argv[1:3])
files = sorted(f for f in os.listdir(banks) if f.endswith(".syx"))
rates = [44100, 48000, 96000]
blocks = [64, 128, 441, 512, 1000]


def m(at, *b):
    return f"m {at} " + " ".join(f"{x:02x}" for x in b)


def write(name, lines):
    with open(os.path.join(out, name + ".txt"), "w") as f:
        f.write("\n".join(lines) + "\n")


# Every sound of every bank on every engine: a chord, a repeat, the wheel, the release.
for engine in range(3):
    for n, f in enumerate(files):
        rate, block = rates[n % 3], blocks[n % 5]
        run = lambda s: f"run {max(1, int(s * rate / block))}"
        L = [f"rate {rate}", f"block {block}", f"cart {banks}/{f}", f"set engineType {engine}",
             "set modWheel 80", "set modWheelPitch 1", "set modWheelAmp 1"]
        for p in range(32):
            L += [f"prog {p}", m(0, 0x90, 48, 100), m(7, 0x90, 60, 90), m(block // 2, 0x90, 64, 40), run(.35),
                  m(3, 0x90, 60, 127), run(.1), m(0, 0xB0, 1, 100), run(.25), m(0, 0x80, 48, 0), m(9, 0x80, 60, 0),
                  run(.05), m(0, 0x80, 64, 0), m(0, 0xB0, 1, 0), run(.3)]
        write(f"bank_e{engine}_{n:02d}", L)

# Random playing with every setting in motion.
op_ints = {"egRate1": 99, "egRate2": 99, "egRate3": 99, "egRate4": 99, "egLevel1": 99, "egLevel2": 99,
           "egLevel3": 99, "egLevel4": 99, "breakpoint": 99, "lScaleDepth": 99, "rScaleDepth": 99, "lKeyScale": 3,
           "rKeyScale": 3, "rateScaling": 7, "ampModeSens": 3, "keyVelocity": 7, "outputLevel": 99, "mode": 1,
           "frequencyCoarse": 31, "frequencyFine": 99, "on": 1}
globals_ = {"feedback": 7, "lfoRate": 99, "lfoDelay": 99, "lfoPmDepth": 99, "lfoAmpDepth": 99, "lfoKeySync": 1,
            "oscKeySync": 1, "lfoWaveform": 5, "pitchModSens": 7, "monoMode": 1, "monoPriority": 2, "glissando": 1,
            "portamentoTm": 99, "engineType": 2, "pitchRangeUp": 24, "pitchRangeDown": 24, "pitchStep": 12,
            "modWheel": 99, "modWheelPitch": 1, "modWheelAmp": 1, "modWheelEgBias": 1, "modFoot": 99,
            "modFootPitch": 1, "modFootAmp": 1, "modFootEgBias": 1, "modBreath": 99, "modBreathPitch": 1,
            "modBreathAmp": 1, "modAftertouch": 99, "modAftertouchPitch": 1, "modAftertouchAmp": 1,
            "modAftertouchEgBias": 1, "pitchEgRate1": 99, "pitchEgRate2": 99, "pitchEgRate3": 99, "pitchEgRate4": 99,
            "pitchEgLevel1": 99, "pitchEgLevel2": 99, "pitchEgLevel3": 99, "pitchEgLevel4": 99, "mpeEnabled": 1,
            "mpeBendRange": 96}
floats = {"cutoff": (0, 1), "resonance": (0, 1), "output": (0, 1), "masterTuneAdj": (-1, 1)}

with open(os.path.join(out, "just.scl"), "w") as f:
    f.write("! just.scl\n!\nFive limit just intonation\n 12\n!\n16/15\n9/8\n6/5\n5/4\n4/3\n45/32\n3/2\n8/5\n5/3\n9/5\n15/8\n2/1\n")
with open(os.path.join(out, "edo19.scl"), "w") as f:
    f.write("! 19\n!\n19 equal\n 19\n!\n" + "".join(f"{1200 * i / 19:.5f}\n" for i in range(1, 19)) + "2/1\n")
with open(os.path.join(out, "white.kbm"), "w") as f:
    f.write("! white keys\n12\n0\n127\n60\n69\n440.0\n7\n0\nx\n1\nx\n2\n3\nx\n4\nx\n5\nx\n6\n")
with open(os.path.join(out, "seven.scl"), "w") as f:
    f.write("! seven\n!\nSeven notes\n 7\n!\n9/8\n5/4\n4/3\n3/2\n5/3\n15/8\n2/1\n")

for seed in range(int(sys.argv[3]) if len(sys.argv) > 3 else 120):
    r = random.Random(seed)
    rate, block = r.choice(rates + [88200, 192000]), r.choice([1, 17, 32, 64, 100, 256, 441, 512, 1024, 2048])
    L = [f"rate {rate}", f"block {block}", f"cart {banks}/{r.choice(files)}", f"prog {r.randrange(32)}",
         "set pitchRangeUp 3", "set pitchRangeDown 3"]
    mode = seed % 6
    if mode == 1:
        L.append(f"scl {out}/{r.choice(['just', 'edo19'])}.scl")
    if mode == 2:
        L += [f"scl {out}/seven.scl", f"kbm {out}/white.kbm"]
    if mode == 3:
        L += ["set mpeEnabled 1", f"set mpeBendRange {r.choice([12, 48])}"]
    if mode == 4:
        L += ["set monoMode 1", f"set monoPriority {r.randrange(3)}"]
    held = []
    for _ in range(int(4 * rate / block / 6) if block > 16 else 1500):
        ev = []
        for _ in range(r.choice([0, 0, 1, 1, 2, 4])):
            at = r.randrange(block)
            ch = r.randrange(16) if mode == 3 else 0
            k = r.random()
            if k < .45 and len(held) < 20:
                # Dexed wraps notes below 0 to very high ones, so stay clear of them.
                note = r.randrange(64 if mode == 1 else 36, 96)
                held.append((ch, note))
                ev.append((at, 0x90 | ch, note, r.randrange(1, 128)))
            elif k < .75 and held:
                c, note = held.pop(r.randrange(len(held)))
                ev.append((at, 0x80 | c, note, 0))
            elif k < .82:
                ev.append((at, 0xE0 | ch, r.randrange(128), r.randrange(128)))
            elif k < .86:
                ev.append((at, 0xD0 | ch, r.randrange(128)))
            elif k < .97:
                cc = r.choice([1, 2, 4, 5, 64, 65, 74, 1, 4])
                ev.append((at, 0xB0 | ch, cc, r.randrange(128)))
            elif k < .98:
                ev.append((at, 0xB0, 123, 0))
                held.clear()
            elif k < .985:
                ev.append((at, 0xB0, 120, 0))
                held.clear()
            elif mode != 3:
                ev.append((at, 0xC0, r.randrange(32)))
                held.clear()
            elif r.random() < .5:
                for c, v in [(101, 0), (100, 6), (6, r.randrange(16))]:
                    ev.append((at, 0xB0, c, v))
        L += [m(*e) for e in sorted(ev, key=lambda e: e[0])]
        while r.random() < .35:
            k = r.random()
            if k < .5:
                n = r.choice(list(op_ints))
                L.append(f"set op{r.randint(1, 6)}{n} {r.randint(0, op_ints[n])}")
            elif k < .55:
                L.append(f"set op{r.randint(1, 6)}detune {r.randint(-7, 7)}")
            elif k < .85:
                n = r.choice(list(globals_))
                if mode != 3 and n.startswith("mpe") or n == "monoMode" and r.random() < .7:
                    continue
                L.append(f"set {n} {r.randint(0, globals_[n])}")
            elif k < .9:
                L.append(f"set algorithm {r.randint(1, 32)}")
            elif k < .92:
                L.append(f"set transpose {r.randint(-12, 12)}")
                held.clear()
            else:
                n = r.choice(list(floats))
                lo, hi = floats[n]
                L.append(f"set {n} {r.choice([lo, hi, hi, round(r.uniform(lo, hi), 3)])}")
        # Dexed reacts to a value that goes away and comes back within one buffer; Dexide does not.
        sets = {}
        while L[-1].startswith("set") and not L[-1].startswith("set pitchRange") and len(sets) < 50:
            line = L.pop()
            sets.setdefault(line.split()[1], line)
        L += reversed(sets.values())
        L.append(f"run {r.randint(1, 6) if block > 16 else r.randint(1, 60)}")
    write(f"random_{seed:03d}", L)
