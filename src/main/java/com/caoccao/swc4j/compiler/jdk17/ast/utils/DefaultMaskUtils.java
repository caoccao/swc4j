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

import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;

/**
 * Describes the overload that calculates default values. It has all parameters of the method and additional bit masks,
 * whose bits tell which parameters are undefined.
 */
public final class DefaultMaskUtils {
    /**
     * The number of parameters that one mask stands for.
     */
    public static final int MASK_SIZE = 31;
    /**
     * The bit of the first mask that tells the overload that super calls it.
     */
    public static final int MASK_SUPER = 1 << 31;

    private DefaultMaskUtils() {
    }

    /**
     * Get the bit of a parameter in its mask.
     *
     * @param index the index of the parameter
     * @return the bit
     */
    public static int getBit(int index) {
        return 1 << index % MASK_SIZE;
    }

    /**
     * Get the number of masks.
     *
     * @param parameterCount the number of the parameters
     * @return the number of masks
     */
    public static int getMaskCount(int parameterCount) {
        return (parameterCount + MASK_SIZE - 1) / MASK_SIZE;
    }

    /**
     * Get the name of the overload.
     *
     * @param name the name of the method in the class file
     * @return the name of the overload
     */
    public static String getMaskedName(String name) {
        // No method of the program can have this name, so it never overrides the overload
        return ConstantJavaMethod.METHOD_INIT.equals(name) ? name : name + JvmNameUtils.getInternalName("default");
    }

    /**
     * Get the additional parameters of the overload. The last one of a constructor only distinguishes it from other
     * constructors.
     *
     * @param isConstructor  true for a constructor
     * @param parameterCount the number of the parameters
     * @return the parameter descriptors
     */
    public static String getMaskedParameters(boolean isConstructor, int parameterCount) {
        return ConstantJavaType.ABBR_INTEGER.repeat(getMaskCount(parameterCount))
                + (isConstructor ? ConstantJavaType.LJAVA_LANG_VOID : "");
    }
}
