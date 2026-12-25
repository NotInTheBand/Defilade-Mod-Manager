extends RefCounted

# Never loaded by the stand-in, so the reader may not load it either.
static var ran := print("unused.gd was loaded")
