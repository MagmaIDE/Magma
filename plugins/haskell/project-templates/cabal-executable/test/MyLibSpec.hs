module MyLibSpec (spec) where

import MyLib (greet)
import Test.Hspec

spec :: Spec
spec = do
  describe "greet" $ do
    it "greets by name" $ do
      greet "world" `shouldBe` "Hello, world!"
