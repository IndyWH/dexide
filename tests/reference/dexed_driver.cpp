// Plays a scenario file through the original Dexed and writes the raw samples.
#include "PluginProcessor.h"
#include <fstream>
#include <sstream>
#include <iostream>
#include <cstdlib>
#include <memory>
#include <new>

// Dexed reads a few values before it sets them (Lfo::phase_, Lfo::delaystate_, ProcessorVoice::channel).
// Zero-filled memory gives the same result on every run.
void *operator new(std::size_t n) { if (void *p = std::calloc(1, n ? n : 1)) return p; throw std::bad_alloc(); }
void operator delete(void *p) noexcept { std::free(p); }
void operator delete(void *p, std::size_t) noexcept { std::free(p); }

int main(int argc, char **argv) {
    juce::ScopedJuceInitialiser_GUI init;
    std::ifstream in(argv[1]);
    std::ofstream out(argv[2], std::ios::binary);
    auto owner = std::make_unique<DexedAudioProcessor>();
    DexedAudioProcessor &p = *owner;
    double rate = 48000; int block = 512; bool ready = false;
    juce::MidiBuffer q; std::string line;
    p.setEngineType(1);
    double secs = 0;
    auto prep = [&] { if (!ready) { p.setPlayConfigDetails(0, 2, rate, block); p.prepareToPlay(rate, block); ready = true; } };
    while (std::getline(in, line)) {
        std::istringstream s(line); std::string cmd; if (!(s >> cmd) || cmd[0] == '#') continue;
        if (cmd == "rate") s >> rate;
        else if (cmd == "block") s >> block;
        else if (cmd == "set") {
            std::string n; float v; s >> n >> v; prep();
            auto *a = p.parameters.getParameter(n);
            if (!a) { std::cerr << "no param " << n << "\n"; return 1; }
            if (a->getValue() != a->convertTo0to1(v)) a->setValueNotifyingHost(a->convertTo0to1(v));
            if (n == "engineType") p.setEngineType((int) v);
        }
        else if (cmd == "cart") { std::string f; s >> f; prep(); Cartridge c; c.load(juce::File(f)); p.loadCartridge(c); }
        else if (cmd == "prog") { int n; s >> n; prep(); p.setCurrentProgram(n); }
        else if (cmd == "scl") { std::string f; s >> f; prep(); p.applySCLTuning(juce::File(f)); }
        else if (cmd == "kbm") { std::string f; s >> f; prep(); p.applyKBMMapping(juce::File(f)); }
        else if (cmd == "save") { std::string f; s >> f; prep(); juce::MemoryBlock mb; p.getStateInformation(mb); juce::File(f).replaceWithData(mb.getData(), mb.getSize()); }
        else if (cmd == "savecart") { std::string f; int n; s >> f >> n; Cartridge c = p.currentCart; c.packProgram(p.activeProgram, n); c.saveVoice(juce::File(f)); }
        else if (cmd == "m") { int at; s >> at; std::vector<uint8_t> b; int x; while (s >> std::hex >> x) b.push_back((uint8_t) x); q.addEvent(b.data(), (int) b.size(), at); }
        else if (cmd == "run") {
            int n; s >> n; prep();
            for (int i = 0; i < n; i++) {
                juce::AudioSampleBuffer buf(2, block); buf.clear();
                auto t = juce::Time::getHighResolutionTicks();
                p.processBlock(buf, q); q.clear();
                secs += juce::Time::highResolutionTicksToSeconds(juce::Time::getHighResolutionTicks() - t);
                out.write((const char *) buf.getReadPointer(0), block * sizeof(float));
            }
        }
    }
    std::cerr << "seconds " << secs << "\n";
    p.releaseResources();
    out.close();
    _Exit(0);
}
