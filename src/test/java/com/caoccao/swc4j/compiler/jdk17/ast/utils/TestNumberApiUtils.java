/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.exceptions.JsRangeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Test;

import java.math.BigInteger;

/**
 * Checks the power guard against exact magnitudes at a small size limit.
 */
public class TestNumberApiUtils {
    @Test
    public void testPowerSizeLimit() {
        int maxBits = 16;
        for (int i = -9; i <= 9; ++i) {
            BigInteger base = BigInteger.valueOf(i);
            for (int j = 0; j <= 20; ++j) {
                BigInteger count = BigInteger.valueOf(j);
                BigInteger expected = base.pow(j);
                if (expected.abs().bitLength() > maxBits) {
                    Assertions.assertThatThrownBy(() -> NumberApiUtils.power(base, count, maxBits)).as("%s ** %s", base, count).isInstanceOf(JsRangeError.class);
                } else {
                    Assertions.assertThat(NumberApiUtils.power(base, count, maxBits)).as("%s ** %s", base, count).isEqualTo(expected);
                }
            }
        }
    }
}
