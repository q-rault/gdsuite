extends Node2D

func _ready():
	var peer = PacketPeerUDP.new()
	print(peer.bind(0, "127.0.0.1"))
	print(peer.set_dest_address("127.0.0.1", peer.get_local_port()))
	print(peer.put_packet(var_to_bytes(-42)))
	print(peer.wait())
	print(bytes_to_var(peer.get_packet()))
	peer.close()
	print(peer.is_bound())
