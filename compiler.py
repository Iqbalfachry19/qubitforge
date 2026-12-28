from qiskit import qasm2
from qiskit_aer import AerSimulator

with open("bell.qasm") as f:
    qc = qasm2.loads(f.read())

sim = AerSimulator()
counts = sim.run(qc, shots=1024).result().get_counts()
print(counts)  # contoh: {'00': 518, '11': 506}