(import ./main :as m)

(assert (= (m/greet "world") "Hello, world!") "greets by name")

(print "all tests passed")
