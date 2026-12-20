#!/usr/bin/env python3
"""Minimal native CLAP host smoke test. Does not install or open a DAW."""
import ctypes as c
import math
from pathlib import Path
V = c.c_void_p
U = c.c_uint32
B = c.c_bool
F = c.CFUNCTYPE
class Version(c.Structure): _fields_=[('major',U),('minor',U),('revision',U)]
class Entry(c.Structure): _fields_=[('version',Version),('init',F(B,c.c_char_p)),('deinit',F(None)),('factory',F(V,c.c_char_p))]
class Factory(c.Structure): _fields_=[('count',F(U,V)),('descriptor',F(V,V,U)),('create',F(V,V,V,c.c_char_p))]
class Host(c.Structure): _fields_=[('version',Version),('data',V),('name',c.c_char_p),('vendor',c.c_char_p),('url',c.c_char_p),('version_string',c.c_char_p),('extension',F(V,V,c.c_char_p)),('restart',F(None,V)),('process',F(None,V)),('callback',F(None,V))]
class Plugin(c.Structure): _fields_=[('descriptor',V),('data',V),('init',F(B,V)),('destroy',F(None,V)),('activate',F(B,V,c.c_double,U,U)),('deactivate',F(None,V)),('start',F(B,V)),('stop',F(None,V)),('reset',F(None,V)),('process',F(c.c_int32,V,V)),('extension',F(V,V,c.c_char_p)),('main',F(None,V))]
class Header(c.Structure): _fields_=[('size',U),('time',U),('space',c.c_uint16),('type',c.c_uint16),('flags',U)]
class Note(c.Structure): _fields_=[('header',Header),('id',c.c_int32),('port',c.c_int16),('channel',c.c_int16),('key',c.c_int16),('velocity',c.c_double)]
class Input(c.Structure): _fields_=[('context',V),('size',F(U,V)),('get',F(V,V,U))]
class Output(c.Structure): _fields_=[('context',V),('push',F(B,V,V))]
class Buffer(c.Structure): _fields_=[('data32',c.POINTER(c.POINTER(c.c_float))),('data64',V),('channels',U),('latency',U),('constant',c.c_uint64)]
class Process(c.Structure): _fields_=[('time',c.c_int64),('frames',U),('transport',V),('inputs',V),('outputs',c.POINTER(Buffer)),('input_count',U),('output_count',U),('events_in',c.POINTER(Input)),('events_out',c.POINTER(Output))]
class Params(c.Structure): _fields_=[('count',F(U,V))]
class Latency(c.Structure): _fields_=[('get',F(U,V))]
class State(c.Structure): _fields_=[('save',F(B,V,V)),('load',F(B,V,V))]
class WriteStream(c.Structure): _fields_=[('context',V),('write',F(c.c_int64,V,V,c.c_uint64))]
class ReadStream(c.Structure): _fields_=[('context',V),('read',F(c.c_int64,V,V,c.c_uint64))]

root=Path(__file__).resolve().parent.parent
path=root/'dist/BIRD.clap/Contents/MacOS/BIRD'
lib=c.CDLL(str(path))
entry=Entry.in_dll(lib,'clap_entry')
assert entry.init(str(path).encode())
factory_ptr=entry.factory(b'clap.plugin-factory')
factory=c.cast(factory_ptr,c.POINTER(Factory)).contents
assert factory.count(factory_ptr)==1
callbacks=[F(V,V,c.c_char_p)(lambda *_:None)]+[F(None,V)(lambda *_:None) for _ in range(3)]
host=Host(Version(1,2,2),None,b'BIRD Test Host',b'BIRD',b'',b'1',*callbacks)
plugin_ptr=factory.create(factory_ptr,c.byref(host),b'audio.bird.waveguide')
assert plugin_ptr
plugin=c.cast(plugin_ptr,c.POINTER(Plugin)).contents
assert plugin.init(plugin_ptr)
params=c.cast(plugin.extension(plugin_ptr,b'clap.params'),c.POINTER(Params)).contents
count=params.count(plugin_ptr)
assert count==106, count  # 70 synth + 5 FX × 7 (on, mode, 4 bars, mix) + the hidden edit counter
assert plugin.activate(plugin_ptr,48000.,1,256)
latency=c.cast(plugin.extension(plugin_ptr,b'clap.latency'),c.POINTER(Latency)).contents.get(plugin_ptr)
assert latency==72, latency
assert plugin.start(plugin_ptr)
left=(c.c_float*256)(); right=(c.c_float*256)()
channels=(c.POINTER(c.c_float)*2)(left,right)
buffer=Buffer(channels,None,2,0,0)
events=[]
in_size=F(U,V)(lambda _:len(events))
in_get=F(V,V,U)(lambda _,i:c.addressof(events[i]))
out_push=F(B,V,V)(lambda *_:True)
inputs=Input(None,in_size,in_get); outputs=Output(None,out_push)
process=Process(0,256,None,None,c.pointer(buffer),0,1,c.pointer(inputs),c.pointer(outputs))
assert plugin.process(plugin_ptr,c.byref(process))!=0
assert max(abs(x) for x in left)==0
peak=0.
for block in range(64):
    events[:]=[Note(Header(c.sizeof(Note),64,0,0,0),-1,0,0,60,0.8)] if block==0 else []
    process.time=block*256
    assert plugin.process(plugin_ptr,c.byref(process))!=0
    if block==0: assert all(x==0 for x in left[:64]), 'Note sounded before its sample timestamp'
    assert all(math.isfinite(x) and abs(x)<=1 for x in [*left,*right])
    peak=max(peak,*map(abs,left),*map(abs,right))
assert peak>0.001
plugin.stop(plugin_ptr)
plugin.deactivate(plugin_ptr)
state=c.cast(plugin.extension(plugin_ptr,b'clap.state'),c.POINTER(State)).contents
saved=bytearray()
def write(_,data,size): saved.extend(c.string_at(data,size)); return size
write_callback=F(c.c_int64,V,V,c.c_uint64)(write)
stream=WriteStream(None,write_callback)
assert state.save(plugin_ptr,c.byref(stream)) and len(saved)>100
position=0
def read(_,data,size):
    global position
    part=bytes(saved[position:position+size]);c.memmove(data,part,len(part));position+=len(part);return len(part)
read_callback=F(c.c_int64,V,V,c.c_uint64)(read)
reader=ReadStream(None,read_callback)
assert state.load(plugin_ptr,c.byref(reader))
plugin.destroy(plugin_ptr);entry.deinit()
vst=c.CDLL(str(root/'dist/BIRD.vst3/Contents/MacOS/BIRD'))
vst.GetPluginFactory.restype=V
assert vst.GetPluginFactory()
print(f'PASS: CLAP lifecycle, {count} parameters, stereo processing, sample-timed note, state save/load ({len(saved)} bytes), VST3 factory export. Peak {20*math.log10(peak):.1f} dBFS.')
