import os
import math
from PIL import Image, ImageDraw, ImageFont, ImageFilter

out_dir = r"c:\Users\C\Documents\app projects\uphold\assets\covers"
os.makedirs(out_dir, exist_ok=True)

def create_gradient(size, c1, c2, c3=None, direction="diag"):
    w, h = size
    img = Image.new("RGBA", (w, h))
    draw = ImageDraw.Draw(img)
    for y in range(h):
        for x in range(w):
            if direction == "diag":
                t = (x + y) / (w + h)
            elif direction == "radial":
                dx = (x - w/2) / (w/2)
                dy = (y - h/2) / (h/2)
                t = min(1.0, math.sqrt(dx*dx + dy*dy))
            else:
                t = y / h
            
            if c3 and t > 0.5:
                sub_t = (t - 0.5) * 2
                r = int(c2[0] * (1 - sub_t) + c3[0] * sub_t)
                g = int(c2[1] * (1 - sub_t) + c3[1] * sub_t)
                b = int(c2[2] * (1 - sub_t) + c3[2] * sub_t)
            elif c3:
                sub_t = t * 2
                r = int(c1[0] * (1 - sub_t) + c2[0] * sub_t)
                g = int(c1[1] * (1 - sub_t) + c2[1] * sub_t)
                b = int(c1[2] * (1 - sub_t) + c2[2] * sub_t)
            else:
                r = int(c1[0] * (1 - t) + c2[0] * t)
                g = int(c1[1] * (1 - t) + c2[1] * t)
                b = int(c1[2] * (1 - t) + c2[2] * t)
            draw.point((x, y), fill=(r, g, b, 255))
    return img

def try_font(size):
    try:
        return ImageFont.truetype("arial.ttf", size)
    except:
        return ImageFont.load_default()

def try_bold_font(size):
    try:
        return ImageFont.truetype("arialbd.ttf", size)
    except:
        return try_font(size)

print("Generating your_essentials.png...")
img1 = Image.new("RGBA", (512, 512), (18, 12, 45, 255))
d1 = ImageDraw.Draw(img1)
c_layer = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
cd1 = ImageDraw.Draw(c_layer)
cd1.ellipse([100, -80, 560, 400], fill=(138, 43, 226, 230)) # purple
cd1.ellipse([-60, 160, 360, 560], fill=(65, 105, 225, 230)) # royal blue
cd1.ellipse([200, 240, 520, 540], fill=(255, 20, 147, 210)) # deep pink
c_layer = c_layer.filter(ImageFilter.GaussianBlur(55))
img1 = Image.alpha_composite(img1, c_layer)

d1 = ImageDraw.Draw(img1)
d1.text((36, 36), "★ UPHOLD", fill=(255, 255, 255, 210), font=try_bold_font(18))
d1.text((36, 280), "Your", fill=(255, 255, 255, 255), font=try_bold_font(56))
d1.text((36, 340), "Essentials", fill=(255, 255, 255, 255), font=try_bold_font(56))
d1.text((36, 430), "Made for You • Lossless Studio", fill=(240, 240, 255, 200), font=try_font(18))
img1.save(os.path.join(out_dir, "your_essentials.png"))

print("Generating dracula.png...")
img2 = Image.new("RGBA", (512, 512), (10, 12, 18, 255))
d2 = ImageDraw.Draw(img2)
fog = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
fd = ImageDraw.Draw(fog)
fd.ellipse([160, 120, 350, 300], fill=(220, 240, 255, 190))
fd.ellipse([80, 220, 240, 360], fill=(255, 120, 50, 140))
fd.ellipse([280, 220, 440, 360], fill=(255, 120, 50, 140))
fog = fog.filter(ImageFilter.GaussianBlur(40))
img2 = Image.alpha_composite(img2, fog)
d2 = ImageDraw.Draw(img2)
d2.rectangle([120, 260, 390, 380], fill=(20, 22, 28, 255))
d2.text((36, 40), "NEW RELEASE", fill=(139, 92, 246, 230), font=try_bold_font(15))
d2.text((36, 410), "Dracula (with JENNIE)", fill=(255, 255, 255, 255), font=try_bold_font(28))
d2.text((36, 445), "Tame Impala", fill=(180, 185, 200, 220), font=try_font(18))
img2.save(os.path.join(out_dir, "dracula.png"))

print("Generating wiped_out.png...")
img3 = Image.new("RGBA", (512, 512), (230, 232, 235, 255))
d3 = ImageDraw.Draw(img3)
d3.rectangle([0, 220, 512, 512], fill=(24, 26, 30, 255))
d3.line([(256, 130), (256, 360)], fill=(15, 15, 18, 255), width=6)
for ang in [20, 60, 120, 160, 200, 240, 300, 340]:
    rad = math.radians(ang)
    ex = int(256 + math.cos(rad) * 65)
    ey = int(140 + math.sin(rad) * 45)
    d3.line([(256, 140), (ex, ey)], fill=(15, 15, 18, 255), width=4)
d3.text((36, 36), "THE NEIGHBOURHOOD", fill=(20, 22, 25, 240), font=try_bold_font(16))
d3.text((36, 420), "Wiped Out!", fill=(255, 255, 255, 255), font=try_bold_font(32))
d3.text((36, 460), "11 Tracks • Studio Master", fill=(170, 175, 185, 220), font=try_font(16))
img3.save(os.path.join(out_dir, "wiped_out.png"))

print("Generating alt_ctrl.png...")
img4 = Image.new("RGBA", (512, 512), (18, 24, 20, 255))
g_layer = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
gd = ImageDraw.Draw(g_layer)
gd.ellipse([100, 40, 420, 360], fill=(52, 211, 153, 140))
g_layer = g_layer.filter(ImageFilter.GaussianBlur(60))
img4 = Image.alpha_composite(img4, g_layer)
d4 = ImageDraw.Draw(img4)
d4.text((36, 40), "ALT CTRL", fill=(167, 243, 208, 255), font=try_bold_font(42))
d4.text((36, 260), "2026", fill=(255, 255, 255, 255), font=try_bold_font(90))
d4.text((36, 420), "We Recommend • Best of 2026", fill=(209, 250, 229, 220), font=try_bold_font(16))
d4.text((36, 450), "Alternative, Indie & Darkwave", fill=(160, 190, 180, 200), font=try_font(16))
img4.save(os.path.join(out_dir, "alt_ctrl.png"))

print("Generating random_access_memories.png...")
img5 = Image.new("RGBA", (512, 512), (8, 9, 12, 255))
d5 = ImageDraw.Draw(img5)
d5.chord([156, 130, 356, 330], 90, 270, fill=(210, 215, 230, 255)) # Silver
d5.chord([156, 130, 356, 330], 270, 90, fill=(245, 190, 50, 255))  # Gold
d5.line([(256, 120), (256, 340)], fill=(8, 9, 12, 255), width=6)
d5.text((36, 36), "DAFT PUNK", fill=(200, 205, 215, 200), font=try_bold_font(16))
d5.text((36, 410), "Random Access Memories", fill=(255, 255, 255, 255), font=try_bold_font(24))
d5.text((36, 445), "Get Lucky • Lose Yourself to Dance", fill=(160, 165, 180, 200), font=try_font(16))
img5.save(os.path.join(out_dir, "random_access_memories.png"))

print("Generating currents.png...")
img6 = Image.new("RGBA", (512, 512), (22, 12, 38, 255))
d6 = ImageDraw.Draw(img6)
for i in range(16):
    y = 120 + i * 16
    d6.line([(40, y), (512-40, y)], fill=(168, 85, 247, 180), width=3)
d6.ellipse([216, 200, 296, 280], fill=(245, 245, 255, 255)) # chrome sphere
d6.text((36, 36), "TAME IMPALA", fill=(216, 180, 254, 220), font=try_bold_font(16))
d6.text((36, 420), "Currents", fill=(255, 255, 255, 255), font=try_bold_font(32))
d6.text((36, 460), "Let It Happen • The Less I Know The Better", fill=(190, 160, 220, 200), font=try_font(16))
img6.save(os.path.join(out_dir, "currents.png"))

print("Generating peakkk.png...")
img7 = Image.new("RGBA", (512, 512), (32, 28, 42, 255))
d7 = ImageDraw.Draw(img7)
bg_glow = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
bgd = ImageDraw.Draw(bg_glow)
bgd.ellipse([100, 100, 420, 420], fill=(255, 180, 160, 130))
bg_glow = bg_glow.filter(ImageFilter.GaussianBlur(50))
img7 = Image.alpha_composite(img7, bg_glow)
d7 = ImageDraw.Draw(img7)
d7.ellipse([180, 200, 332, 340], fill=(240, 235, 230, 255)) # head
d7.polygon([(190, 220), (220, 140), (240, 210)], fill=(240, 235, 230, 255)) # ear L
d7.polygon([(322, 220), (292, 140), (272, 210)], fill=(240, 235, 230, 255)) # ear R
d7.ellipse([210, 240, 240, 270], fill=(40, 40, 45, 255))
d7.ellipse([272, 240, 302, 270], fill=(40, 40, 45, 255))
d7.ellipse([218, 244, 228, 254], fill=(255, 255, 255, 255))
d7.ellipse([280, 244, 290, 254], fill=(255, 255, 255, 255))
d7.polygon([(252, 280), (260, 280), (256, 288)], fill=(244, 114, 182, 255))
d7.text((36, 40), "PINNED PLAYLIST", fill=(192, 132, 252, 220), font=try_bold_font(15))
d7.text((36, 420), "peakkk", fill=(255, 255, 255, 255), font=try_bold_font(32))
d7.text((36, 460), "81 tracks • Daily Essentials", fill=(180, 175, 195, 200), font=try_font(16))
img7.save(os.path.join(out_dir, "peakkk.png"))

print("Generating night_drive.png...")
img8 = Image.new("RGBA", (512, 512), (14, 10, 24, 255))
d8 = ImageDraw.Draw(img8)
for i in range(12):
    y = 250 + i * 22
    d8.line([(0, y), (512, y)], fill=(147, 51, 234, 140), width=2)
d8.chord([156, 80, 356, 280], 180, 360, fill=(244, 63, 94, 240))
d8.text((36, 36), "STUDIO MIX", fill=(244, 114, 182, 220), font=try_bold_font(15))
d8.text((36, 420), "Night Drive", fill=(255, 255, 255, 255), font=try_bold_font(32))
d8.text((36, 460), "M83, The Neighbourhood, Kavinsky", fill=(210, 180, 215, 200), font=try_font(16))
img8.save(os.path.join(out_dir, "night_drive.png"))

print("All covers generated successfully!")
